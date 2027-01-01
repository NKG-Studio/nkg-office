use crate::{
    formula::display,
    package::escape,
    sheet::{Cell, Cells, Sheet},
    table_io::literal,
};
use anyhow::{Result, ensure};
use encoding_rs::{Encoding, GB18030, UTF_8};
use scraper::{ElementRef, Html, Selector};
use std::{borrow::Cow, sync::Arc};

fn decode(bytes: &[u8]) -> Result<Cow<'_, str>> {
    let (encoding, skip) = Encoding::for_bom(bytes).unwrap_or_else(|| {
        if std::str::from_utf8(bytes).is_ok() {
            (UTF_8, 0)
        } else {
            (GB18030, 0)
        }
    });
    let (s, bad) = encoding.decode_without_bom_handling(&bytes[skip..]);
    ensure!(
        !bad && !s.contains('\0'),
        "无法识别文本编码，请使用 UTF-8、带 BOM 的 UTF-16 或 GB18030"
    );
    Ok(s)
}
fn delimiter(ext: &str) -> u8 {
    match ext {
        "tsv" | "txt" => b'\t',
        "psv" => b'|',
        _ => b',',
    }
}
fn sniff(ext: &str, s: &str) -> u8 {
    if !matches!(ext, "csv" | "txt") {
        return delimiter(ext);
    }
    let mut counts = [0; 4];
    let options = [
        delimiter(ext),
        if ext == "csv" { b'\t' } else { b',' },
        b';',
        b'|',
    ];
    let mut quoted = false;
    for byte in s.bytes() {
        if byte == b'"' {
            quoted = !quoted
        }
        if quoted {
            continue;
        }
        if matches!(byte, b'\r' | b'\n') {
            if counts.iter().any(|n| *n > 0) {
                break;
            } else {
                continue;
            }
        }
        if let Some(i) = options.iter().position(|&b| b == byte) {
            counts[i] += 1
        }
    }
    let top = counts.iter().max().unwrap();
    options[counts.iter().position(|v| v == top).unwrap()]
}
fn field(s: &str) -> Cell {
    let raw = if s.starts_with(['=', '\'']) {
        literal(s)
    } else {
        s.to_owned()
    };
    Cell {
        raw,
        ..Default::default()
    }
}
pub fn open(ext: &str, bytes: &[u8]) -> Result<Vec<Sheet>> {
    let s = decode(bytes)?;
    if matches!(ext, "html" | "htm") {
        return tables(&s);
    }
    let mut source = s.as_ref();
    let mut sep = sniff(ext, source);
    if let Some((header, body)) = source.split_once('\n') {
        let h = header.trim_end_matches('\r');
        if h.len() == 5
            && h.as_bytes()[..4].eq_ignore_ascii_case(b"sep=")
            && b",;\t|".contains(&h.as_bytes()[4])
        {
            sep = h.as_bytes()[4];
            source = body;
        }
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(sep)
        .from_reader(source.as_bytes());
    let mut cells = Cells::new();
    for (y, row) in reader.records().enumerate() {
        let row = row?;
        ensure!(y < 1048576 && row.len() <= 16384, "文本表格超出行列上限");
        for (x, s) in row.iter().enumerate() {
            if !s.is_empty() || x + 1 == row.len() {
                cells.insert((x as u32, y as u32), field(s));
            }
        }
    }
    Ok(vec![Sheet {
        name: "Sheet1".into(),
        cells: Arc::new(cells),
    }])
}
fn tables(s: &str) -> Result<Vec<Sheet>> {
    let html = Html::parse_document(s);
    let table = Selector::parse("table").unwrap();
    let tr = Selector::parse("tr").unwrap();
    let mut sheets = vec![];
    for node in html.select(&table) {
        let mut cells = Cells::new();
        let mut occupied = vec![0; 16384];
        for (y, row) in node
            .select(&tr)
            .filter(|r| {
                r.ancestors()
                    .filter_map(ElementRef::wrap)
                    .find(|n| n.value().name() == "table")
                    == Some(node)
            })
            .enumerate()
        {
            ensure!(y < 1048576, "网页表格行数过多");
            let mut x = 0;
            for c in row
                .child_elements()
                .filter(|e| matches!(e.value().name(), "td" | "th"))
            {
                while x < occupied.len() && occupied[x] > y {
                    x += 1
                }
                let span = |key: &str| {
                    c.attr(key)
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 16384)
                };
                let end = x + span("colspan");
                ensure!(end <= 16384, "网页表格列数过多");
                occupied[x..end].fill(y + span("rowspan"));
                let mut value = field(c.text().collect::<String>().trim());
                value.bold = c.value().name() == "th";
                cells.insert((x as u32, y as u32), value);
                x = end;
            }
        }
        if !cells.is_empty() {
            sheets.push(Sheet {
                name: format!("Table{}", sheets.len() + 1),
                cells: Arc::new(cells),
            })
        }
    }
    ensure!(!sheets.is_empty(), "网页中未找到表格");
    Ok(sheets)
}
pub fn save(ext: &str, sheet: &Sheet) -> Result<Vec<u8>> {
    let (w, h) = sheet
        .cells
        .keys()
        .fold((1, 1), |(w, h), &(x, y)| (w.max(x + 1), h.max(y + 1)));
    ensure!(
        u64::from(w) * u64::from(h) <= 10_000_000,
        "导出范围过大，请使用 XLSX 格式"
    );
    let html = matches!(ext, "html" | "htm");
    let mut page = String::new();
    if html {
        page.push_str("<!doctype html><meta charset=\"utf-8\"><table>")
    }
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter(ext))
        .terminator(csv::Terminator::CRLF)
        .from_writer(vec![0xef, 0xbb, 0xbf]);
    for y in 0..h {
        let values = (0..w).map(|x| {
            let pos = (x, y);
            let value = display(&sheet.cells, pos);
            if let Some(cell) = sheet.cells.get(&pos) {
                if matches!(
                    cell.format,
                    crate::table_io::NumberFormat::Date
                        | crate::table_io::NumberFormat::Time
                        | crate::table_io::NumberFormat::Timestamp
                ) {
                    return cell.format.render(value);
                }
            }
            value
        });
        if html {
            page.push_str("<tr>");
            for v in values {
                page.push_str("<td>");
                page.push_str(&escape(&v));
                page.push_str("</td>")
            }
            page.push_str("</tr>");
        } else {
            writer.write_record(values)?
        }
    }
    if html {
        page.push_str("</table>");
        return Ok(page.into_bytes());
    }
    Ok(writer.into_inner()?)
}
