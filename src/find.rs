use crate::{Doc, Session, formula};
use eframe::egui::*;
use nkg_ui as kit;

// Order results by sheet, row, column. For other document types each result
// represents one paragraph, slide object or PDF page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Hit(pub usize, pub usize, pub usize);

#[derive(Default)]
pub(crate) struct Find {
    pub open: bool,
    pub query: String,
    pub hits: Vec<Hit>,
    pub current: usize,
    pub typing: bool,
    focus: bool,
    stale: bool,
    pdf_text: Option<Vec<String>>,
    unreadable: usize,
}

impl Find {
    pub fn start(&mut self) {
        self.open = true;
        self.focus = true;
    }

    pub fn invalidate(&mut self) {
        self.stale = true;
        self.pdf_text = None;
    }

    pub fn matches(&self, hit: Hit) -> bool {
        self.open && !self.stale && self.hits.binary_search(&hit).is_ok()
    }

    fn index_pdf(&mut self, pages: &[crate::pdf::Page]) {
        use std::{collections::HashMap, sync::Arc};
        let mut sources = HashMap::new();
        self.unreadable = 0;
        self.pdf_text = Some(
            pages
                .iter()
                .map(|page| {
                    if page.data.is_empty() {
                        return String::new();
                    }
                    // Reordered, duplicated and merged pages refer to their original source.
                    let doc = sources
                        .entry(Arc::as_ptr(&page.data))
                        .or_insert_with(|| lopdf::Document::load_mem(&page.data).ok());
                    doc.as_ref()
                        .and_then(|d| d.extract_text(&[page.number as u32 + 1]).ok())
                        .unwrap_or_else(|| {
                            self.unreadable += 1;
                            String::new()
                        })
                })
                .collect(),
        );
    }

    pub fn refresh(&mut self, doc: &Doc) {
        self.stale = false;
        self.current = 0;
        self.hits.clear();
        if self.query.is_empty() {
            return;
        }
        let needle = self.query.to_lowercase();
        let found = |text: &str| text.to_lowercase().contains(&needle);
        match doc {
            Doc::Book(sheets) => {
                for (page, sheet) in sheets.iter().enumerate() {
                    for (&(x, y), cell) in sheet.cells.iter() {
                        if found(&cell.raw)
                            || ((cell.raw.starts_with('=')
                                || cell.format != crate::table_io::NumberFormat::General)
                                && found(
                                    &cell.format.render(formula::display(&sheet.cells, (x, y))),
                                ))
                        {
                            self.hits.push(Hit(page, y as usize, x as usize));
                        }
                    }
                }
                self.hits.sort_unstable();
            }
            Doc::Slides(slides) => {
                for (page, slide) in slides.iter().enumerate() {
                    for (i, item) in slide.items.iter().enumerate() {
                        if found(&item.body) {
                            self.hits.push(Hit(page, i, 0));
                        }
                    }
                }
            }
            Doc::Word(blocks) => {
                for (i, b) in blocks.iter().enumerate() {
                    if found(&b.body) {
                        self.hits.push(Hit(i, 0, 0));
                    }
                }
            }
            Doc::Pdf(pages) => {
                if self.pdf_text.is_none() {
                    self.index_pdf(pages);
                }
                for (i, text) in self.pdf_text.iter().flatten().enumerate() {
                    if found(text) {
                        self.hits.push(Hit(i, 0, 0));
                    }
                }
            }
        }
    }

    fn location(&self, doc: &Doc) -> String {
        let Some(&Hit(page, row, col)) = self.hits.get(self.current) else {
            if self.query.is_empty() {
                return String::new();
            }
            return if matches!(doc, Doc::Pdf(_)) {
                "未找到可提取的匹配文字".into()
            } else {
                "无匹配项".into()
            };
        };
        match doc {
            Doc::Book(s) => format!("{} · {}{}", s[page].name, formula::col(col as u32), row + 1),
            Doc::Slides(_) => format!("第 {} 页 · 对象 {}", page + 1, row + 1),
            Doc::Word(_) => format!("第 {} 段", page + 1),
            Doc::Pdf(_) => format!("第 {} 页", page + 1),
        }
    }
}

impl Session {
    pub fn jump(&mut self, step: isize) {
        let v = &mut self.view;
        let f = &mut v.find;
        if f.hits.is_empty() {
            return;
        }
        f.current = (f.current as isize + step).rem_euclid(f.hits.len() as isize) as usize;
        let Hit(page, row, col) = f.hits[f.current];
        v.page = page;
        match self.doc {
            Doc::Book(_) => v.cell = (col as u32, row as u32),
            Doc::Slides(_) => v.object = row,
            _ => {}
        }
        v.reveal = true;
    }

    pub fn find_bar(&mut self, ui: &mut Ui) {
        let f = &mut self.view.find;
        f.typing = false;
        if self.view.playing || !f.open {
            return;
        }
        let id = ui.scope_id().with("find");
        let focus = std::mem::take(&mut f.focus);
        if focus {
            ui.memory_mut(|m| m.request_focus(id));
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(text::CCursorRange::two(
                text::CCursor::new(0),
                text::CCursor::new(f.query.chars().count()),
            )));
            state.store(ui.ctx(), id);
        }
        let typing = ui.memory(|m| m.has_focus(id));
        let mut close = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut prev = ui.input_mut(|i| {
            i.consume_key(Modifiers::SHIFT, Key::F3)
                || typing && i.consume_key(Modifiers::SHIFT, Key::Enter)
        });
        let mut next = ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::F3)
                || typing && i.consume_key(Modifiers::NONE, Key::Enter)
        });
        let mut changed = false;
        let compact = ui.available_width() < 500.;
        ui.horizontal(|ui| {
            ui.label(egui_phosphor::regular::MAGNIFYING_GLASS);
            let hint = if compact {
                "搜索工作簿"
            } else if matches!(self.doc, Doc::Book(_)) {
                "搜索全部工作表、值或公式"
            } else {
                "搜索当前文档"
            };
            let w = (ui.available_width() * 0.42).clamp(130., 390.);
            let field = ui.add(kit::search(&mut f.query, hint).desired_width(w).id(id));
            changed = field.changed();
            if changed || f.stale {
                f.refresh(&self.doc);
            }
            let count = f.hits.len();
            let has = count > 0;
            if has && !compact {
                ui.label(format!("{} / {count}", f.current + 1));
            }
            prev |= ui
                .add_enabled(has, Button::new(egui_phosphor::regular::ARROW_UP))
                .on_hover_text("上一个  Shift + Enter")
                .clicked();
            next |= ui
                .add_enabled(has, Button::new(egui_phosphor::regular::ARROW_DOWN))
                .on_hover_text("下一个  Enter")
                .clicked();
            close |= ui
                .button(egui_phosphor::regular::X)
                .on_hover_text("关闭搜索  Esc")
                .clicked();
            if f.unreadable > 0 {
                ui.label(format!("{} 页无法提取", f.unreadable));
            }
            if !compact {
                let position = f.location(&self.doc);
                ui.add(Label::new(RichText::new(&position).color(kit::MUTED)).truncate())
                    .on_hover_text(position);
            }
            if next || prev {
                field.request_focus();
            }
            if close {
                field.surrender_focus();
            }
        });
        if compact && !f.query.is_empty() {
            let position = f.location(&self.doc);
            let count = f.hits.len();
            let label = if count == 0 {
                position
            } else {
                format!("{} / {count}    {position}", f.current + 1)
            };
            ui.add(Label::new(RichText::new(&label).color(kit::MUTED)).truncate())
                .on_hover_text(label);
        }
        f.typing = typing || ui.memory(|m| m.has_focus(id));
        if close {
            f.open = false;
        } else if changed || next || prev || focus {
            self.jump(if changed {
                0
            } else if prev {
                -1
            } else if next {
                1
            } else {
                0
            });
            ui.ctx().request_repaint();
        }
    }
}
