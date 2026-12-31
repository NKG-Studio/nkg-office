use crate::{View, formula::*, package::*};
use anyhow::{Result, ensure};
use eframe::egui::*;
use nkg_ui as kit;
use roxmltree::Document;
use rust_xlsxwriter::{Format, Formula, Workbook};
use std::{collections::BTreeMap, sync::Arc};

pub type Pos = (u32, u32);
pub type Cells = BTreeMap<Pos, Cell>;
#[derive(Clone, Default, PartialEq)]
pub struct Cell {
    pub raw: String,
    pub cache: String,
    pub bold: bool,
    pub fill: Option<[u8; 3]>,
}
#[derive(Clone, PartialEq)]
pub struct Sheet {
    pub name: String,
    pub cells: Arc<Cells>,
}
impl Sheet {
    pub fn new(i: usize) -> Self {
        Self {
            name: format!("Sheet{i}"),
            cells: Default::default(),
        }
    }
    fn set(&mut self, p: Pos, s: String) {
        let c = Arc::make_mut(&mut self.cells).entry(p).or_default();
        c.raw = s;
        c.cache.clear();
    }
}
pub fn open(data: &[u8]) -> Result<Vec<Sheet>> {
    let parts = unpack(data)?;
    let path = "xl/workbook.xml";
    let rels = links(&parts, path)?;
    let doc = Document::parse(xml(&parts, path)?)?;
    let mut strings = vec![];
    if let Ok(shared) = xml(&parts, "xl/sharedStrings.xml") {
        for si in Document::parse(shared)?
            .descendants()
            .filter(|n| n.has_tag_name("si"))
        {
            strings.push(text(si))
        }
    }
    let mut styles = vec![];
    if let Ok(style) = xml(&parts, "xl/styles.xml") {
        let style = Document::parse(style)?;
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
    let mut sheets = vec![];
    for node in doc.descendants().filter(|n| n.has_tag_name("sheet")) {
        let Some(file) = node.attribute((REL, "id")).and_then(|k| rels.get(k)) else {
            continue;
        };
        let sheet = Document::parse(xml(&parts, file)?)?;
        let mut cells = Cells::new();
        for node in sheet.descendants().filter(|n| n.has_tag_name("c")) {
            let Some(pos) = node.attribute("r").and_then(address) else {
                continue;
            };
            let val = find(node, "v").and_then(|n| n.text()).unwrap_or("");
            let kind = node.attribute("t");
            let mut cache = String::new();
            let raw = if let Some(f) = find(node, "f").and_then(|n| n.text()) {
                cache = val.into();
                format!("={f}")
            } else {
                let mut s = match kind {
                    Some("s") => val
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| strings.get(i))
                        .cloned()
                        .unwrap_or_default(),
                    Some("inlineStr") => text(node),
                    Some("b") => if val == "1" { "TRUE" } else { "FALSE" }.into(),
                    _ => val.into(),
                };
                if matches!(kind, Some("s" | "inlineStr" | "str"))
                    && (s.starts_with(['=', '\'']) || s.parse::<f64>().is_ok())
                {
                    s.insert(0, '\'')
                }
                s
            };
            let (bold, fill) = node
                .attribute("s")
                .and_then(|v| v.parse::<usize>().ok())
                .and_then(|i| styles.get(i))
                .copied()
                .unwrap_or_default();
            cells.insert(
                pos,
                Cell {
                    raw,
                    cache,
                    bold,
                    fill,
                },
            );
        }
        sheets.push(Sheet {
            name: node.attribute("name").unwrap_or("Sheet").into(),
            cells: Arc::new(cells),
        });
    }
    ensure!(!sheets.is_empty(), "没有可读取的工作表");
    Ok(sheets)
}
pub fn save(sheets: &[Sheet]) -> Result<Vec<u8>> {
    let mut book = Workbook::new();
    for s in sheets {
        let ws = book.add_worksheet().set_name(&s.name)?;
        for (&pos, c) in s.cells.iter() {
            let (x, y) = (pos.0 as u16, pos.1);
            let mut fmt = Format::new();
            if c.bold {
                fmt = fmt.set_bold()
            }
            if let Some([r, g, b]) = c.fill {
                fmt = fmt.set_background_color(u32::from_be_bytes([0, r, g, b]))
            }
            let raw = &c.raw;
            if raw.starts_with('=') && raw.len() > 1 {
                ws.write_formula_with_format(
                    y,
                    x,
                    Formula::new(raw).set_result(display(&s.cells, pos)),
                    &fmt,
                )?;
            } else if raw.is_empty() {
                ws.write_blank(y, x, &fmt)?;
            } else if let Ok(v) = raw.parse::<f64>()
                && v.is_finite()
                && raw.len() <= 15
                && !(raw.len() > 1 && raw.starts_with('0') && !raw.starts_with("0."))
            {
                ws.write_number_with_format(y, x, v, &fmt)?;
            } else {
                ws.write_string_with_format(y, x, raw.strip_prefix('\'').unwrap_or(raw), &fmt)?;
            }
        }
    }
    Ok(book.save_to_buffer()?)
}

pub fn ui(ui: &mut Ui, sheets: &mut Vec<Sheet>, v: &mut View) {
    v.page = v.page.min(sheets.len() - 1);
    ui.horizontal(|ui| {
        if ui.button("＋ 工作表").clicked() {
            let mut i = sheets.len() + 1;
            while sheets
                .iter()
                .any(|s| s.name.eq_ignore_ascii_case(&format!("Sheet{i}")))
            {
                i += 1
            }
            v.page = sheets.len();
            v.cell = (0, 0);
            sheets.push(Sheet::new(i))
        }
        kit::fade_scrollbars(ui, |ui| {
            ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (i, s) in sheets.iter().enumerate() {
                        if ui.selectable_label(i == v.page, &s.name).clicked() {
                            v.page = i;
                            v.cell = (0, 0)
                        }
                    }
                })
            })
        });
    });
    let s = &mut sheets[v.page];
    let (x, y) = v.cell;
    let id = ui.scope_id().with(("formula", v.page, x, y));
    let editing = ui.memory(|m| m.has_focus(id));
    let mut c = s.cells.get(&v.cell).cloned().unwrap_or_default();
    let mut focus = false;
    if !editing {
        for event in ui.input(|i| i.events.clone()) {
            match event {
                Event::Paste(data) => {
                    for (j, row) in data.lines().enumerate() {
                        for (i, val) in row.split('\t').enumerate() {
                            let p = (x + i as u32, y + j as u32);
                            if p.0 < 16384 && p.1 < 1048576 {
                                s.set(p, val.into())
                            }
                        }
                    }
                    c = s.cells.get(&v.cell).cloned().unwrap_or_default();
                }
                Event::Copy => ui.ctx().copy_text(c.raw.clone()),
                Event::Text(t) if !t.is_empty() => {
                    c.raw = t;
                    c.cache.clear();
                    focus = true;
                }
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::ArrowUp => v.cell.1 = y.saturating_sub(1),
                    Key::ArrowDown => v.cell.1 = (y + 1).min(1048575),
                    Key::ArrowLeft => v.cell.0 = x.saturating_sub(1),
                    Key::ArrowRight | Key::Tab => v.cell.0 = (x + 1).min(16383),
                    Key::Delete | Key::Backspace => {
                        c.raw.clear();
                        c.cache.clear();
                    }
                    Key::Enter | Key::F2 => focus = true,
                    _ => {}
                },
                _ => {}
            }
        }
    }
    let moved = v.cell != (x, y);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}{}", col(x), y + 1))
                .color(kit::ACCENT)
                .strong(),
        );
        ui.toggle_value(&mut c.bold, RichText::new("B").strong())
            .on_hover_text("加粗");
        let mut rgb = c.fill.unwrap_or([255, 225, 164]);
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            c.fill = Some(rgb)
        }
        if ui.button("清除底色").clicked() {
            c.fill = None
        }
        ui.label("ƒx");
        let r = ui.add(kit::search(&mut c.raw, "输入内容或公式，如 =SUM(A1:A8)").id(id));
        if r.changed() {
            c.cache.clear()
        }
        if focus {
            r.request_focus()
        }
        if editing && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            v.cell.1 = (y + 1).min(1048575)
        }
    });
    if s.cells.get(&(x, y)).cloned().unwrap_or_default() != c {
        Arc::make_mut(&mut s.cells).insert((x, y), c);
    }
    let (w, h) = (116., 29.);
    let selected = v.cell;
    kit::fade_scrollbars(ui, |ui| {
        ScrollArea::both()
            .id_salt(("grid", v.page))
            .auto_shrink([false; 2])
            .show_viewport(ui, |ui, vp| {
                let origin = ui.cursor().min;
                let extent = s.cells.keys().fold(
                    (selected.0.max(30), selected.1.max(300)),
                    |(a, b), &(x, y)| (a.max(x), b.max(y)),
                );
                ui.set_min_size(vec2((extent.0 + 10) as f32 * w, (extent.1 + 30) as f32 * h));
                let cell_rect = |x: u32, y: u32| {
                    Rect::from_min_size(
                        origin + vec2(48. + x as f32 * w, (y + 1) as f32 * h),
                        vec2(w, h),
                    )
                };
                if moved {
                    ui.scroll_to_rect(
                        cell_rect(selected.0, selected.1).expand2(vec2(48., h)),
                        None,
                    )
                }
                let xs = (vp.left() / w) as u32..((vp.right() / w) as u32 + 1).min(16384);
                let ys = (vp.top() / h) as u32..((vp.bottom() / h) as u32 + 1).min(1048576);
                let head = origin + vp.min.to_vec2();
                let clip = ui
                    .clip_rect()
                    .intersect(Rect::from_min_max(head + vec2(48., h), ui.clip_rect().max));
                let p = ui.painter().with_clip_rect(clip);
                for y in ys.clone() {
                    for x in xs.clone() {
                        let rect = cell_rect(x, y);
                        let pos = (x, y);
                        let c = s.cells.get(&pos);
                        let mut bg = Color32::from_rgb(249, 250, 252);
                        if let Some([r, g, b]) = c.and_then(|c| c.fill) {
                            bg = Color32::from_rgb(r, g, b)
                        }
                        let active = selected == pos;
                        p.rect_filled(rect, 0, bg);
                        p.rect_stroke(
                            rect,
                            0,
                            if active {
                                Stroke::new(2., kit::ACCENT)
                            } else {
                                Stroke::new(0.5, Color32::from_gray(202))
                            },
                            StrokeKind::Inside,
                        );
                        if let Some(c) = c {
                            let line = display(&s.cells, pos);
                            let painter = p.with_clip_rect(rect.shrink(3.));
                            let align = if line.parse::<f64>().is_ok() {
                                Align2::RIGHT_CENTER
                            } else {
                                Align2::LEFT_CENTER
                            };
                            let point = align.pos_in_rect(&rect.shrink(6.));
                            let color = if bg.intensity() < 0.45 {
                                Color32::WHITE
                            } else {
                                Color32::from_gray(35)
                            };
                            painter.text(point, align, &line, FontId::proportional(14.), color);
                            if c.bold {
                                painter.text(
                                    point + vec2(0.65, 0.),
                                    align,
                                    line,
                                    FontId::proportional(14.),
                                    color,
                                );
                            }
                        }
                        let hit = ui.interact(
                            rect.intersect(clip),
                            ui.scope_id().with(pos),
                            Sense::click(),
                        );
                        if hit.clicked() {
                            v.cell = pos
                        }
                        if hit.double_clicked() {
                            ui.memory_mut(|m| m.request_focus(id))
                        }
                    }
                }
                let header = |rect: Rect, t: String, on: bool| {
                    ui.painter().rect_filled(
                        rect,
                        0,
                        if on {
                            kit::ACCENT
                        } else {
                            Color32::from_rgb(218, 225, 233)
                        },
                    );
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        t,
                        FontId::proportional(13.),
                        kit::ACCENT_INK,
                    );
                };
                for x in xs {
                    header(
                        Rect::from_min_size(pos2(cell_rect(x, 0).left(), head.y), vec2(w, h)),
                        col(x),
                        x == selected.0,
                    )
                }
                for y in ys {
                    header(
                        Rect::from_min_size(pos2(head.x, cell_rect(0, y).top()), vec2(48., h)),
                        (y + 1).to_string(),
                        y == selected.1,
                    )
                }
                header(
                    Rect::from_min_size(head, vec2(48., h)),
                    String::new(),
                    false,
                );
            })
    });
}
