//! Spreadsheet import/export. Column and row numbers in the editor are zero-based.
use crate::{
    delimited,
    formula::display,
    package::{find, pack, unpack, xml},
    sheet::{Cell, Cells, Sheet},
};
use anyhow::{Context, Result, ensure};
use excel::{
    FileFormat, Value,
    write::{CellValue, Color, Format, Workbook},
};
use roxmltree::Document;
use std::{
    io::{Cursor, Read},
    sync::Arc,
};

pub const INPUT: &[&str] = &[
    "xlsx", "xls", "xlsb", "xlsm", "xlt", "xltx", "xltm", "ods", "ots", "fods", "xml", "csv",
    "tsv", "txt", "psv", "htm", "html", "et", "ett",
];
pub const OUTPUT: &[(&str, &str)] = &[
    ("xlsx", "Excel 工作簿"),
    ("xls", "Excel 97–2003"),
    ("ods", "OpenDocument 表格"),
    ("xltx", "Excel 模板"),
    ("csv", "逗号分隔"),
    ("tsv", "制表符分隔"),
    ("txt", "制表符文本"),
    ("psv", "竖线分隔"),
    ("html", "网页表格"),
];
pub fn lossy(sheets: &[Sheet]) -> bool {
    sheets.len() != 1
        || sheets[0].cells.values().any(|c| {
            c.raw.starts_with('=')
                || c.bold
                || c.fill.is_some()
                || c.format != NumberFormat::General
        })
}
pub fn single(ext: &str) -> bool {
    matches!(ext, "csv" | "tsv" | "txt" | "psv" | "html" | "htm")
}
pub fn preferred(ext: &str) -> &'static str {
    match ext {
        "ots" | "fods" => "ods",
        "htm" => "html",
        _ => OUTPUT
            .iter()
            .find(|(k, _)| ext.eq_ignore_ascii_case(k))
            .map(|v| v.0)
            .unwrap_or("xlsx"),
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub enum NumberFormat {
    #[default]
    General,
    Decimal,
    Thousands,
    Percent,
    Currency,
    Date,
    Time,
    Timestamp,
    Scientific,
}
impl NumberFormat {
    pub const ALL: [Self; 9] = [
        Self::General,
        Self::Decimal,
        Self::Thousands,
        Self::Percent,
        Self::Currency,
        Self::Date,
        Self::Time,
        Self::Timestamp,
        Self::Scientific,
    ];
    pub fn label(self) -> &'static str {
        [
            "常规",
            "数值",
            "千分位",
            "百分比",
            "人民币",
            "日期",
            "时间",
            "日期时间",
            "科学计数",
        ][self as usize]
    }
    fn code(self) -> &'static str {
        [
            "General",
            "0.00",
            "#,##0.00",
            "0.00%",
            r##""¥"#,##0.00"##,
            "yyyy-mm-dd",
            "hh:mm:ss",
            "yyyy-mm-dd hh:mm:ss",
            "0.00E+00",
        ][self as usize]
    }
    fn parse(code: &str, date: bool) -> Self {
        let code = code.to_ascii_lowercase();
        if date {
            if code.contains('h') || code.contains('s') {
                if code.contains('y') || code.contains('d') {
                    Self::Timestamp
                } else {
                    Self::Time
                }
            } else {
                Self::Date
            }
        } else if code.contains('%') {
            Self::Percent
        } else if code.contains(['¥', '￥']) {
            Self::Currency
        } else if code.contains("e+") {
            Self::Scientific
        } else if code.contains("#,##0") {
            Self::Thousands
        } else if code == "0.00" {
            Self::Decimal
        } else {
            Self::General
        }
    }
    pub fn render(self, value: String) -> String {
        let Ok(n) = value.parse::<f64>() else {
            return value;
        };
        if !n.is_finite() {
            return value;
        }
        match self {
            Self::General => value,
            Self::Percent => format!("{:.2}%", n * 100.),
            Self::Decimal => format!("{n:.2}"),
            Self::Scientific => format!("{n:.2E}"),
            Self::Thousands | Self::Currency => {
                let mut s = format!("{:.2}", n.abs());
                let mut i = s.len() - 3;
                while i > 3 {
                    i -= 3;
                    s.insert(i, ',')
                }
                if self == Self::Currency {
                    s.insert(0, '¥')
                }
                if n < 0. {
                    s.insert(0, '-')
                }
                s
            }
            Self::Date | Self::Time | Self::Timestamp if (0.0..2958466.).contains(&n) => {
                let d = excel::date::from_serial(n, false);
                let t = format!("{:02}:{:02}:{:02}", d.hour, d.minute, d.second as u32);
                match self {
                    Self::Date => d.ymd(),
                    Self::Time => t,
                    _ => format!("{} {t}", d.ymd()),
                }
            }
            _ => value,
        }
    }
}
type Style = (bool, Option<[u8; 3]>);
fn styles(data: &[u8]) -> Result<Vec<Style>> {
    let mut styles = vec![];
    if !data.starts_with(b"PK") {
        return Ok(styles);
    }
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    let mut remaining = 256 * 1024 * 1024u64;
    ensure!(zip.len() < 20000, "工作簿部件过多");
    for i in 0..zip.len() {
        remaining = remaining
            .checked_sub(zip.by_index(i)?.size())
            .context("工作簿解压后超过 256 MiB")?;
    }
    if let Ok(mut f) = zip.by_name("xl/styles.xml") {
        let mut s = String::new();
        f.read_to_string(&mut s)?;
        let style = Document::parse(&s)?;
        let root = style.root_element();
        let fonts: Vec<_> = find(root, "fonts")
            .into_iter()
            .flat_map(|n| n.children())
            .filter(|n| n.is_element())
            .map(|n| find(n, "b").is_some())
            .collect();
        let fills: Vec<_> = find(root, "fills")
            .into_iter()
            .flat_map(|n| n.children())
            .filter(|n| n.is_element())
            .map(|n| {
                let rgb = find(n, "fgColor")?.attribute("rgb")?;
                let [_, r, g, b] = u32::from_str_radix(rgb, 16).ok()?.to_be_bytes();
                Some([r, g, b])
            })
            .collect();
        for xf in find(root, "cellXfs")
            .into_iter()
            .flat_map(|n| n.children())
            .filter(|n| n.is_element())
        {
            let idx = |key: &str| {
                xf.attribute(key)
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(0)
            };
            styles.push((
                fonts.get(idx("fontId")).copied().unwrap_or(false),
                fills.get(idx("fillId")).copied().flatten(),
            ))
        }
    }
    Ok(styles)
}
pub fn literal(text: &str) -> String {
    if text.starts_with(['=', '\'']) || text.parse::<f64>().is_ok() {
        format!("'{text}")
    } else {
        text.into()
    }
}
pub fn open(ext: &str, data: Vec<u8>) -> Result<Vec<Sheet>> {
    if single(ext) {
        return delimited::open(ext, &data);
    }
    if matches!(ext, "xls" | "et" | "xml")
        && !data.starts_with(b"PK")
        && !data.starts_with(&[0xd0, 0xcf])
    {
        let hint = String::from_utf8_lossy(&data[..data.len().min(4096)]).to_ascii_lowercase();
        if hint.contains("<html")
            || hint
                .trim_start_matches(['\u{feff}', ' ', '\r', '\n', '\t'])
                .starts_with("<table")
        {
            return delimited::open("html", &data);
        }
    }
    let styles = styles(&data)?;
    let book =
        excel::Workbook::from_bytes(data).context("无法识别工作簿，文件可能已加密或格式不兼容")?;
    ensure!(
        book.format() != FileFormat::Csv,
        "请将文本文件保存为 CSV、TSV 或 TXT 后打开"
    );
    let mut sheets = vec![];
    for info in book.sheets().iter().filter(|s| s.is_worksheet()) {
        let mut rows = book.rows(&info.name)?.with_formulas(true);
        let mut cells = Cells::new();
        while let Some(row) = rows.next_row()? {
            for c in row.cells() {
                ensure!(row.index < 1048576 && c.col < 16384, "工作表超出支持范围");
                let (bold, fill) = styles.get(c.style as usize).copied().unwrap_or_default();
                let format = NumberFormat::parse(
                    book.number_format(c.style),
                    matches!(c.value, Value::Date(_)),
                );
                let mut cache = String::new();
                let value = match c.value {
                    Value::Date(n) if n >= 1. && book.is_1904() => (n + 1462.).to_string(),
                    Value::Date(n) | Value::Number(n) => n.to_string(),
                    _ => c.value.to_text(),
                };
                let raw = if let Some(formula) = c.formula.filter(|x| !x.is_empty()) {
                    cache = value;
                    excel::formula::to_display(formula)
                } else if matches!(c.value, Value::Text(_)) {
                    literal(&value)
                } else {
                    value
                };
                if raw.is_empty() && !bold && fill.is_none() && format == NumberFormat::General {
                    continue;
                }
                cells.insert(
                    (u32::from(c.col), row.index),
                    Cell {
                        raw,
                        cache,
                        bold,
                        fill,
                        format,
                    },
                );
            }
        }
        sheets.push(Sheet {
            name: info.name.clone(),
            cells: Arc::new(cells),
        });
    }
    ensure!(!sheets.is_empty(), "未找到可读取的工作表");
    Ok(sheets)
}
pub fn encode(sheets: &[Sheet], page: usize, ext: &str) -> Result<Vec<u8>> {
    if single(ext) {
        return delimited::save(ext, sheets.get(page).context("找不到当前工作表")?);
    }
    let file_type = match ext {
        "xls" => FileFormat::Xls,
        "ods" => FileFormat::Ods,
        "xlsx" | "xltx" => FileFormat::Xlsx,
        _ => anyhow::bail!("该格式仅支持导入，请另存为 XLSX"),
    };
    let mut book = Workbook::new();
    let mut formats = std::collections::HashMap::new();
    for s in sheets {
        let id = book.add_sheet(&s.name)?;
        for (&pos, c) in s.cells.iter() {
            let (x, y) = (pos.0 as u16, pos.1);
            ensure!(
                file_type != FileFormat::Xls || x < 256 && y < 65536,
                "XLS 最多支持 65536 行和 256 列，请另存为 XLSX"
            );
            let style = *formats
                .entry((c.bold, c.fill, c.format))
                .or_insert_with(|| {
                    let mut fmt = Format::new();
                    if c.bold {
                        fmt = fmt.bold()
                    }
                    if let Some([r, g, b]) = c.fill {
                        fmt = fmt.fill(Color::rgb(u32::from_be_bytes([0, r, g, b])))
                    }
                    if c.format != NumberFormat::General {
                        fmt = fmt.num_format(c.format.code())
                    }
                    book.add_format(fmt)
                });
            let ws = book.sheet(id);
            if c.raw.starts_with('=') && c.raw.len() > 1 {
                let result = display(&s.cells, pos);
                let cached = result
                    .parse::<f64>()
                    .map(CellValue::Number)
                    .unwrap_or(CellValue::Text(&result));
                ws.formula(y, x, &c.raw, Some(style), cached)?;
            } else if let Some(n) = c.number() {
                ws.write(y, x, n, Some(style))?;
            } else {
                ws.write(
                    y,
                    x,
                    c.raw.strip_prefix('\'').unwrap_or(&c.raw),
                    Some(style),
                )?;
            }
        }
    }
    let bytes = book
        .to_bytes_as(file_type)
        .context("该格式无法保存部分内容，请尝试 XLSX")?;
    if ext != "xltx" {
        return Ok(bytes);
    }
    let mut p = unpack(&bytes)?;
    let key = "[Content_Types].xml";
    let mime = xml(&p, key)?.replace(
        "spreadsheetml.sheet.main+xml",
        "spreadsheetml.template.main+xml",
    );
    p.insert(key.into(), mime.into_bytes());
    pack(p)
}
