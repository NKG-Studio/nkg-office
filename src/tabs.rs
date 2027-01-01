use super::*;

fn same_path(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

pub(super) fn check_destination(path: &Path, others: &[&Path]) -> Result<()> {
    anyhow::ensure!(
        !others.iter().any(|other| same_path(path, other)),
        "「{}」已在另一个标签页中打开，请选择其他文件名。",
        path.display()
    );
    Ok(())
}

impl Office {
    pub(super) fn add(&mut self, mut s: Session) {
        if let Some(p) = s.path.clone() {
            self.remember(p);
        }
        self.epoch += 1;
        s.id = self.epoch;
        self.tabs.push(s);
        self.select(self.tabs.len() - 1);
    }

    pub(super) fn select(&mut self, i: usize) {
        if self.reference == Some(self.tabs[i].id) {
            self.reference = self
                .tabs
                .get(self.active)
                .filter(|old| old.id != self.tabs[i].id && matches!(old.doc, Doc::Book(_)))
                .map(|s| s.id);
        }
        if !matches!(self.tabs[i].doc, Doc::Book(_)) {
            self.reference = None;
        }
        self.active = i;
        self.home = false;
        self.choosing = false;
        self.reveal_tab = true;
    }

    pub(super) fn close_tab(&mut self, i: usize) {
        let s = &self.tabs[i];
        if s.dirty && !confirm(&format!("「{}」有未保存的更改，确定放弃并关闭？", s.name()))
        {
            return;
        }
        if self.reference == Some(s.id) {
            self.reference = None;
        }
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.active = 0;
            self.home = true;
            self.choosing = false;
        } else if i == self.active {
            self.reference = None;
            let home = self.home;
            self.select(i.min(self.tabs.len() - 1));
            self.home = home;
        } else if i < self.active {
            self.active -= 1;
        }
    }

    pub(super) fn discard(&self) -> bool {
        let dirty: Vec<_> = self
            .tabs
            .iter()
            .filter(|s| s.dirty)
            .map(Session::name)
            .collect();
        dirty.is_empty()
            || confirm(&format!(
                "以下 {} 份文档尚未保存，确定放弃所有更改并退出？\n{}",
                dirty.len(),
                dirty.join("\n")
            ))
    }

    pub(super) fn open(&mut self, path: PathBuf) -> Result<()> {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|s| s.path.as_deref().is_some_and(|p| same_path(p, &path)))
        {
            self.select(i);
            self.remember(path);
            return Ok(());
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        anyhow::ensure!(
            std::fs::metadata(&path)?.len() <= 256 * 1024 * 1024,
            "文件超过 256 MiB"
        );
        let doc = Doc::read(ext, std::fs::read(&path)?)?;
        self.add(Session::new(doc, Some(path)));
        Ok(())
    }

    pub(super) fn open_many(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        let mut errors = vec![];
        for path in paths {
            if let Err(e) = self.open(path.clone()) {
                errors.push(format!("{}：{e:#}", path.display()));
            }
        }
        self.error = errors.join("\n");
    }

    pub(super) fn shortcuts(&mut self, ui: &mut Ui) {
        if self.tabs.is_empty() || self.choosing {
            return;
        }
        if !self.home && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::W)) {
            self.close_tab(self.active);
            return;
        }
        let back = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab));
        if back || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Tab)) {
            let n = self.tabs.len();
            self.select((self.active + if back { n - 1 } else { 1 }) % n);
        }
        if self.home {
            return;
        }
        let s = &mut self.tabs[self.active];
        if s.view.playing {
            return;
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
            s.view.find.start();
        }
        if !s.view.find.open || !ui.ctx().egui_wants_keyboard_input() {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
                s.undo(false);
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) {
                s.undo(true);
            }
        }
    }

    pub(super) fn tab_bar(&mut self, ui: &mut Ui) {
        if self.tabs.is_empty() {
            return;
        }
        let reveal = std::mem::take(&mut self.reveal_tab);
        let mut select = None;
        let mut close = None;
        let mut reference = self.reference;
        ui.horizontal(|ui| {
            let multi = !self.home
                && matches!(self.tabs[self.active].doc, Doc::Book(_))
                && self
                    .tabs
                    .iter()
                    .filter(|s| matches!(s.doc, Doc::Book(_)))
                    .count()
                    > 1;
            if multi {
                if ui
                    .selectable_label(reference.is_some(), format!("{} 并排", icon::COLUMNS))
                    .on_hover_text("在右侧预览另一份工作簿")
                    .clicked()
                {
                    reference = if reference.is_some() {
                        None
                    } else {
                        self.tabs
                            .iter()
                            .enumerate()
                            .rev()
                            .find(|(i, s)| *i != self.active && matches!(s.doc, Doc::Book(_)))
                            .map(|(_, s)| s.id)
                    };
                }
                ui.separator();
            }
            let width = (ui.available_width() / self.tabs.len() as f32 - 38.).clamp(104., 218.);
            kit::fade_scrollbars(ui, |ui| {
                ScrollArea::horizontal()
                    .id_salt("documents")
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (i, s) in self.tabs.iter().enumerate() {
                                let active = !self.home && i == self.active;
                                let name = s.name();
                                let label = format!(
                                    "{} {}{}",
                                    ICONS[s.doc.kind()],
                                    if s.dirty { "● " } else { "" },
                                    name
                                );
                                let title = s
                                    .path
                                    .as_ref()
                                    .map(|p| p.display().to_string())
                                    .unwrap_or(name);
                                let tab = ui
                                    .add_sized(
                                        [width, kit::CONTROL],
                                        Button::selectable(
                                            active,
                                            RichText::new(label).color(if active {
                                                kit::ACCENT
                                            } else {
                                                COLORS[s.doc.kind()]
                                            }),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(title);
                                if tab.clicked() {
                                    select = Some(i);
                                }
                                if multi && !active && matches!(s.doc, Doc::Book(_)) {
                                    tab.context_menu(|ui| {
                                        if ui.button("在右侧预览").clicked() {
                                            reference = Some(s.id);
                                            ui.close();
                                        }
                                    });
                                }
                                let x =
                                    ui.small_button(icon::X).on_hover_text("关闭文档  Ctrl + W");
                                if x.clicked() || tab.middle_clicked() {
                                    close = Some(i);
                                }
                                if active && reveal {
                                    ui.scroll_to_rect(tab.rect.union(x.rect), None);
                                }
                            }
                        });
                    })
            });
        });
        self.reference = reference;
        if let Some(i) = close {
            self.close_tab(i);
        } else if let Some(i) = select {
            self.select(i);
        }
    }

    pub(super) fn editors(&mut self, ui: &mut Ui) -> Result<()> {
        let active = self.active;
        let other = self
            .reference
            .and_then(|id| self.tabs.iter().position(|s| s.id == id));
        let Some(i) = other else {
            return self.tabs[active].panel(ui, false);
        };
        let mut swap = false;
        let mut close = false;
        ui.columns(2, |cols| -> Result<()> {
            cols[0].horizontal(|ui| {
                ui.strong("编辑");
                ui.add(Label::new(self.tabs[active].name()).truncate());
            });
            self.tabs[active].panel(&mut cols[0], false)?;
            cols[1].horizontal(|ui| {
                swap = ui
                    .button(format!("{} 交换", icon::ARROWS_LEFT_RIGHT))
                    .clicked();
                close = ui
                    .small_button(icon::X)
                    .on_hover_text("退出并排预览")
                    .clicked();
                ui.add(Label::new(format!("只读预览 · {}", self.tabs[i].name())).truncate());
            });
            self.tabs[i].panel(&mut cols[1], true)
        })?;
        if swap {
            self.select(i);
        }
        if close {
            self.reference = None;
        }
        Ok(())
    }
}

impl Session {
    fn panel(&mut self, ui: &mut Ui, preview: bool) -> Result<()> {
        let bounds = ui.available_rect_before_wrap();
        ui.scope_builder(
            UiBuilder::new().scope_id(Id::unique(("document", self.id))),
            |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(bounds));
                if !preview {
                    self.find_bar(ui);
                }
                kit::glass()
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        if preview && let Doc::Book(sheets) = &self.doc {
                            sheet::preview(ui, sheets, &mut self.view);
                            Ok(())
                        } else {
                            self.show(ui)
                        }
                    })
                    .inner
            },
        )
        .inner
    }
}
