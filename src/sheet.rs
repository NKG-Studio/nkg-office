use crate::{View, formula::*, table_io::NumberFormat};
use eframe::egui::*;
use nkg_ui as kit;
use std::{collections::BTreeMap, sync::Arc};

pub type Pos = (u32, u32);
pub type Cells = BTreeMap<Pos, Cell>;
#[derive(Clone, Default, PartialEq)]
pub struct Cell {
    pub raw: String,
    pub cache: String,
    pub bold: bool,
    pub fill: Option<[u8; 3]>,
    pub format: NumberFormat,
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
impl Cell {
    pub fn number(&self) -> Option<f64> {
        let s = &self.raw;
        if s.len() > 15 || (s.starts_with('0') && s.len() > 1 && !s.starts_with("0.")) {
            return None;
        }
        s.parse::<f64>().ok().filter(|n| n.is_finite())
    }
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
        sheet_tabs(ui, sheets, v);
    });
    let s = &mut sheets[v.page];
    let (x, y) = v.cell;
    let id = ui.scope_id().with(("formula", v.page, x, y));
    let editing = ui.memory(|m| m.has_focus(id));
    let mut c = s.cells.get(&v.cell).cloned().unwrap_or_default();
    let mut focus = false;
    if !editing && !v.find.typing && ui.ctx().memory(|m| m.top_modal_layer().is_none()) {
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
    let compact = ui.available_width() < 530.;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{}{}", col(x), y + 1))
                .color(kit::ACCENT)
                .strong(),
        );
        if !compact {
            ui.toggle_value(&mut c.bold, RichText::new("B").strong())
                .on_hover_text("加粗");
            let mut rgb = c.fill.unwrap_or([255, 225, 164]);
            if ui.color_edit_button_srgb(&mut rgb).changed() {
                c.fill = Some(rgb)
            }
            if ui.button("清除底色").clicked() {
                c.fill = None
            }
            ComboBox::from_id_salt("number-format")
                .width(88.)
                .selected_text(c.format.label())
                .show_ui(ui, |ui| {
                    for fmt in NumberFormat::ALL {
                        ui.selectable_value(&mut c.format, fmt, fmt.label());
                    }
                });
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
    grid(ui, s, v, Some(id), v.cell != (x, y));
}

fn sheet_tabs(ui: &mut Ui, sheets: &[Sheet], v: &mut View) {
    kit::fade_scrollbars(ui, |ui| {
        ScrollArea::horizontal().id_salt("sheets").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (i, s) in sheets.iter().enumerate() {
                    let tab = ui.selectable_label(i == v.page, &s.name);
                    if tab.clicked() {
                        v.page = i;
                        v.cell = (0, 0);
                    }
                    if v.reveal && i == v.page {
                        tab.scroll_to_me(None);
                    }
                }
            })
        })
    });
}

pub fn preview(ui: &mut Ui, sheets: &[Sheet], v: &mut View) {
    v.page = v.page.min(sheets.len() - 1);
    sheet_tabs(ui, sheets, v);
    let s = &sheets[v.page];
    let (x, y) = v.cell;
    ui.horizontal(|ui| {
        ui.strong(format!("{}{}", col(x), y + 1));
        ui.add(Label::new(display(&s.cells, v.cell)).truncate());
    });
    grid(ui, s, v, None, false);
}

fn grid(ui: &mut Ui, s: &Sheet, v: &mut View, formula_id: Option<Id>, moved: bool) {
    let (w, h) = (116., 29.);
    let selected = v.cell;
    kit::fade_scrollbars(ui, |ui| {
        let mut area = ScrollArea::both()
            .id_salt(("grid", v.page))
            .auto_shrink([false; 2]);
        if v.reveal {
            let center = vec2(
                48. + (selected.0 as f32 + 0.5) * w,
                (selected.1 as f32 + 1.5) * h,
            );
            area = area.scroll_offset((center - ui.available_size() * 0.5).max(Vec2::ZERO));
        }
        area.show_viewport(ui, |ui, vp| {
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
                    if v.find
                        .matches(crate::find::Hit(v.page, y as usize, x as usize))
                    {
                        bg = if active {
                            Color32::from_rgb(255, 201, 103)
                        } else {
                            Color32::from_rgb(255, 239, 166)
                        };
                    }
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
                        let line = c.format.render(display(&s.cells, pos));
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
                    if hit.double_clicked()
                        && let Some(id) = formula_id
                    {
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
