#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod chrome;
mod delimited;
mod formula;
mod package;
mod pdf;
mod sheet;
mod slides;
mod table_io;
#[cfg(test)]
mod tests;
mod word;
use anyhow::Result;
use eframe::egui::*;
use egui_phosphor::regular as icon;
use nkg_ui as kit;
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Default)]
struct View {
    page: usize,
    object: usize,
    cell: sheet::Pos,
    playing: bool,
    pen: bool,
    zoom: f32,
    preview: Option<pdf::Preview>,
}
fn write_file(path: &Path, data: &[u8]) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[derive(Clone, PartialEq)]
enum Doc {
    Book(Vec<sheet::Sheet>),
    Slides(Vec<slides::Slide>),
    Pdf(Vec<pdf::Page>),
    Word(Vec<word::Block>),
}
const EXT: [&str; 4] = ["xlsx", "pptx", "pdf", "docx"];
const NAMES: [&str; 4] = ["表格", "演示文稿", "PDF", "Word 文档"];
const ICONS: [&str; 4] = [
    icon::TABLE,
    icon::PRESENTATION,
    icon::FILE_PDF,
    icon::FILE_DOC,
];
const COLORS: [Color32; 4] = [
    Color32::from_rgb(103, 217, 166),
    Color32::from_rgb(255, 163, 109),
    Color32::from_rgb(255, 123, 137),
    Color32::from_rgb(129, 184, 255),
];
impl Doc {
    fn new(k: usize) -> Self {
        match k {
            0 => Self::Book(vec![sheet::Sheet::new(1)]),
            1 => Self::Slides(vec![slides::Slide::default()]),
            2 => Self::Pdf(vec![pdf::Page::blank()]),
            _ => Self::Word(vec![word::Block::default()]),
        }
    }
    fn kind(&self) -> usize {
        match self {
            Self::Book(_) => 0,
            Self::Slides(_) => 1,
            Self::Pdf(_) => 2,
            Self::Word(_) => 3,
        }
    }
    fn read(ext: &str, data: Vec<u8>) -> Result<Self> {
        Ok(match ext.to_ascii_lowercase().as_str() {
            ext if table_io::INPUT.contains(&ext) => Self::Book(table_io::open(ext, data)?),
            "pptx" => Self::Slides(slides::open(&data)?),
            "pdf" => Self::Pdf(pdf::open(data)?),
            "docx" => Self::Word(word::open(&data)?),
            _ => anyhow::bail!("请选择支持的表格、PPTX、PDF 或 DOCX 文件"),
        })
    }
    fn encode(&self) -> Result<Vec<u8>> {
        match self {
            Self::Book(b) => table_io::encode(b, 0, "xlsx"),
            Self::Slides(s) => slides::save(s),
            Self::Pdf(p) => pdf::save(p),
            Self::Word(w) => word::save(w),
        }
    }
    fn editor(&mut self, ui: &mut Ui, v: &mut View) -> Result<()> {
        match self {
            Self::Book(s) => {
                sheet::ui(ui, s, v);
                Ok(())
            }
            Self::Slides(s) => slides::ui(ui, s, v),
            Self::Pdf(p) => pdf::ui(ui, p, v),
            Self::Word(w) => word::ui(ui, w, v),
        }
    }
}

struct Session {
    doc: Doc,
    path: Option<PathBuf>,
    imported: bool,
    dirty: bool,
    view: View,
    past: Vec<Doc>,
    future: Vec<Doc>,
    last_edit: f64,
}
impl Session {
    fn new(doc: Doc, path: Option<PathBuf>) -> Self {
        Self {
            doc,
            imported: path.is_some(),
            path,
            dirty: false,
            view: View {
                zoom: 1.,
                ..Default::default()
            },
            past: vec![],
            future: vec![],
            last_edit: -1.,
        }
    }
    fn name(&self) -> String {
        let k = self.doc.kind();
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("未命名{}.{}", NAMES[k], EXT[k]))
    }
    fn undo(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.future, &mut self.past)
        } else {
            (&mut self.past, &mut self.future)
        };
        if let Some(old) = from.pop() {
            to.push(std::mem::replace(&mut self.doc, old));
            self.dirty = true;
            self.last_edit = -1.;
        }
    }
    fn show(&mut self, ui: &mut Ui) -> Result<()> {
        let (now, edit, continuous) = ui.input(|i| {
            (
                i.time,
                !i.events.is_empty() || i.pointer.any_down(),
                i.pointer.any_down() && !i.pointer.any_pressed()
                    || i.events.iter().any(|e| matches!(e, Event::Text(_))),
            )
        });
        let old = edit.then(|| self.doc.clone());
        let result = self.doc.editor(ui, &mut self.view);
        if let Some(old) = old
            && old != self.doc
        {
            if !continuous || now - self.last_edit > 0.55 || self.past.is_empty() {
                self.past.push(old);
                if self.past.len() > 40 {
                    self.past.remove(0);
                }
            }
            self.last_edit = now;
            self.future.clear();
            self.dirty = true;
        }
        result
    }
    fn default_ext(&self) -> &'static str {
        if let Doc::Book(sheets) = &self.doc {
            let ext = self
                .path
                .as_deref()
                .and_then(Path::extension)
                .and_then(|v| v.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let preferred = table_io::preferred(&ext);
            if table_io::single(preferred) && table_io::lossy(sheets) {
                return "xlsx";
            }
            return preferred;
        }
        EXT[self.doc.kind()]
    }
    fn save(&mut self, choice: Option<&str>) -> Result<Option<PathBuf>> {
        let ext = choice.unwrap_or_else(|| self.default_ext());
        let same = self
            .path
            .as_deref()
            .and_then(Path::extension)
            .is_some_and(|e| e.eq_ignore_ascii_case(ext));
        let path = if choice.is_some() || !same || self.imported {
            let mut name = PathBuf::from(self.name());
            if self.imported && same {
                let stem = name.file_stem().unwrap_or_default().to_string_lossy();
                name = PathBuf::from(format!("{stem} - 副本.{ext}"))
            }
            name.set_extension(ext);
            let mut dialog = rfd::FileDialog::new()
                .add_filter(ext.to_uppercase(), &[ext])
                .set_file_name(name.to_string_lossy());
            if let Some(dir) = self.path.as_deref().and_then(Path::parent) {
                dialog = dialog.set_directory(dir)
            }
            let Some(mut out) = dialog.save_file() else {
                return Ok(None);
            };
            if out.extension().is_none() {
                out.set_extension(ext);
            }
            anyhow::ensure!(
                out.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)),
                "请使用 .{ext} 扩展名"
            );
            if self.imported
                && self.path.as_ref() == Some(&out)
                && !confirm("当前版本仅保留支持的格式，覆盖源文件可能丢失内容。确定覆盖？")
            {
                return Ok(None);
            }
            out
        } else {
            self.path.clone().unwrap()
        };
        self.write_to(path, ext).map(Some)
    }
    fn write_to(&mut self, path: PathBuf, ext: &str) -> Result<PathBuf> {
        let (bytes, export_only) = match &self.doc {
            Doc::Book(sheets) => (
                table_io::encode(sheets, self.view.page.min(sheets.len() - 1), ext)?,
                table_io::single(ext) && table_io::lossy(sheets),
            ),
            _ => (self.doc.encode()?, false),
        };
        write_file(&path, &bytes)?;
        if !export_only {
            self.path = Some(path.clone());
            self.dirty = false;
            self.imported = false;
            self.last_edit = -1.;
        }
        Ok(path)
    }
}

fn confirm(msg: &str) -> bool {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("NKG Office")
        .set_description(msg)
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes
}
fn card(ui: &mut Ui, k: usize, cols: usize, card_w: f32) -> Response {
    let frame = kit::glass().inner_margin(14);
    let card = frame.show(ui, |ui| {
        ui.vertical(|ui| {
            ui.set_width(card_w - frame.total_margin().sum().x);
            let h = if cols == 2 { 62. } else { 106. };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
            let center = rect.center();
            let p = ui.painter();
            let shadow = Rect::from_center_size(center + vec2(6., -3.), vec2(h * 0.62, h * 0.73));
            p.rect_filled(
                shadow.translate(vec2(-8., 5.)),
                5,
                COLORS[k].gamma_multiply(0.28),
            );
            p.rect_filled(shadow, 5, COLORS[k].gamma_multiply(0.11));
            p.rect_stroke(
                shadow,
                5,
                Stroke::new(1., COLORS[k].gamma_multiply(0.55)),
                StrokeKind::Inside,
            );
            p.text(
                center + vec2(6., -3.),
                Align2::CENTER_CENTER,
                ICONS[k],
                FontId::proportional(h * 0.48),
                COLORS[k],
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new(NAMES[k]).size(16.).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(icon::ARROW_UP_RIGHT).color(kit::MUTED));
                });
            });
            ui.label(
                RichText::new(if k == 0 {
                    "XLSX · XLS · ODS · CSV".into()
                } else {
                    EXT[k].to_uppercase()
                })
                .size(12.)
                .color(COLORS[k]),
            );
        })
    });
    let button = card
        .response
        .interact(Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    if button.hovered() || button.has_focus() {
        ui.painter().rect_stroke(
            button.rect,
            kit::RADIUS,
            Stroke::new(1., kit::ACCENT),
            StrokeKind::Inside,
        );
    }
    button
}
struct Office {
    logo: TextureHandle,
    session: Option<Session>,
    home: bool,
    error: String,
    recent: Vec<PathBuf>,
    epoch: usize,
    choosing: bool,
}
impl Office {
    fn new(ctx: &Context, brand: ColorImage) -> Self {
        kit::configure(ctx);
        use eframe::egui::epaint::text::{FontInsert, FontPriority, InsertFontFamily};
        ctx.add_font(FontInsert::new(
            "phosphor",
            egui_phosphor::Variant::Regular.font_data(),
            vec![InsertFontFamily {
                family: FontFamily::Proportional,
                priority: FontPriority::Lowest,
            }],
        ));
        Self {
            logo: ctx.load_texture("NKG", brand, TextureOptions::LINEAR),
            session: None,
            home: true,
            error: String::new(),
            recent: vec![],
            epoch: 0,
            choosing: false,
        }
    }
    fn discard(&self) -> bool {
        !self.session.as_ref().is_some_and(|s| s.dirty)
            || confirm("当前文档有未保存的更改。确定放弃更改？")
    }
    fn remember(&mut self, path: PathBuf) {
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(12);
    }
    fn replace(&mut self, s: Session) {
        if !self.discard() {
            return;
        }
        if let Some(p) = s.path.clone() {
            self.remember(p)
        }
        self.epoch += 1;
        self.choosing = false;
        self.home = false;
        self.error.clear();
        self.session = Some(s)
    }
    fn open(&mut self, path: PathBuf) -> Result<()> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or_default();
        anyhow::ensure!(
            std::fs::metadata(&path)?.len() <= 256 * 1024 * 1024,
            "文件超过 256 MiB"
        );
        let doc = Doc::read(ext, std::fs::read(&path)?)?;
        self.replace(Session::new(doc, Some(path)));
        Ok(())
    }
    fn recent_files(&self, ui: &mut Ui) -> Option<PathBuf> {
        let mut chosen = None;
        ui.label(RichText::new("最近文件").strong().size(18.));
        kit::glass().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if self.recent.is_empty() {
                ui.add_space(10.);
                ui.vertical_centered(|ui| {
                    let hint = "将文件拖到窗口，或按 Ctrl + O 打开本地文件";
                    ui.label(RichText::new(hint).color(kit::MUTED));
                });
                ui.add_space(10.);
            }
            for path in &self.recent {
                if ui.selectable_label(false, path.to_string_lossy()).clicked() {
                    chosen = Some(path.clone())
                }
            }
        });
        ui.add_space(6.);
        let notice = "文件仅在本机处理。复杂版式、图表、动画和签名可能丢失，建议保留原件。";
        ui.label(RichText::new(notice).color(kit::MUTED));
        chosen
    }
    fn dashboard(&mut self, ui: &mut Ui) -> Result<()> {
        let mut recent = None;
        kit::fade_scrollbars(ui, |ui| {
            kit::scroll("home").show(ui, |ui| {
                let width = (ui.available_width() - 42.).min(1010.);
                ui.add_space((ui.available_height() * 0.09).max(22.));
                ui.horizontal_top(|ui| {
                    ui.add_space((ui.available_width() - width) / 2.);
                    ui.vertical(|ui| {
                        ui.set_width(width - 12.);
                        ui.heading(RichText::new("新建文件").strong().size(24.));
                        ui.add_space(12.);
                        let cols = if width < 790. { 2 } else { 4 };
                        let card_w = (width - 12. - 14. * (cols as f32 - 1.)) / cols as f32;
                        for row in 0..4 / cols {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 14.;
                                for k in row * cols..(row + 1) * cols {
                                    let button = card(ui, k, cols, card_w);
                                    if button.clicked() {
                                        self.replace(Session::new(Doc::new(k), None))
                                    }
                                }
                            });
                            ui.add_space(6.);
                        }
                        ui.add_space(12.);
                        recent = self.recent_files(ui);
                    });
                });
            })
        });
        if let Some(p) = recent {
            self.open(p)?
        }
        Ok(())
    }
    fn workspace(&mut self, ui: &mut Ui) -> Result<()> {
        if ui.input(|i| i.viewport().close_requested()) && !self.discard() {
            ui.ctx().send_viewport_cmd(ViewportCommand::CancelClose);
        }
        if let Some(path) = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned())) {
            self.open(path)?
        }
        let mut open = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::O));
        let copy = ui.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::S));
        let mut save = copy || ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        let mut as_copy = copy;
        if let Some(s) = &mut self.session
            && !self.home
        {
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
                s.undo(false)
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) {
                s.undo(true)
            }
        }
        let bar = kit::liquid();
        if !self
            .session
            .as_ref()
            .is_some_and(|s| s.view.playing && !self.home)
        {
            bar.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(kit::TOP_BAR - bar.total_margin().sum().y);
                ui.horizontal(|ui| {
                    ui.image((self.logo.id(), Vec2::splat(kit::CONTROL)));
                    if ui.available_width() > 820. || self.home {
                        ui.label(RichText::new("NKG Office").strong().size(16.));
                    }
                    ui.separator();
                    if ui
                        .selectable_label(self.home, icon::HOUSE)
                        .on_hover_text("工作台")
                        .clicked()
                    {
                        self.home = true
                    }
                    if let Some(s) = &mut self.session {
                        let name = format!(
                            "{} {}{}",
                            ICONS[s.doc.kind()],
                            s.name(),
                            if s.dirty { " *" } else { "" }
                        );
                        let w = (ui.available_width() - 495.).clamp(78., 345.);
                        if ui
                            .add_sized([w, 28.], Button::selectable(!self.home, name).truncate())
                            .on_hover_text(s.name())
                            .clicked()
                        {
                            self.home = false
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        chrome::controls(ui);
                        ui.separator();
                        if !self.home
                            && let Some(s) = self.session.as_mut()
                        {
                            save |= ui
                                .add(kit::primary(format!("{} 保存", icon::FLOPPY_DISK)))
                                .on_hover_text("Ctrl + S")
                                .clicked();
                            if ui
                                .button("另存为")
                                .on_hover_text("Ctrl + Shift + S")
                                .clicked()
                            {
                                save = true;
                                as_copy = true
                            }
                            if ui
                                .add_enabled(
                                    !s.future.is_empty(),
                                    Button::new(icon::ARROW_CLOCKWISE),
                                )
                                .on_hover_text("重做 Ctrl + Y")
                                .clicked()
                            {
                                s.undo(true)
                            }
                            if ui
                                .add_enabled(
                                    !s.past.is_empty(),
                                    Button::new(icon::ARROW_COUNTER_CLOCKWISE),
                                )
                                .on_hover_text("撤销 Ctrl + Z")
                                .clicked()
                            {
                                s.undo(false)
                            }
                        }
                        open |= if self.home {
                            ui.add(kit::primary(format!("{} 打开文件", icon::FOLDER_OPEN)))
                        } else {
                            ui.button(icon::FOLDER_OPEN)
                        }
                        .on_hover_text("打开 Ctrl + O")
                        .clicked();
                        chrome::drag_space(ui);
                    });
                });
            });
        }
        if open
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("支持的文件", &[table_io::INPUT, &EXT[1..]].concat())
                .add_filter("表格", table_io::INPUT)
                .add_filter("演示、PDF 与文档", &EXT[1..])
                .pick_file()
        {
            self.open(path)?
        }
        if let Some(s) = &mut self.session {
            let mut format = None;
            if save && matches!(s.doc, Doc::Book(_)) && (as_copy || s.path.is_none() || s.imported)
            {
                self.choosing = true;
                save = false;
            }
            if self.choosing {
                let preferred = s.default_ext();
                let modal = Modal::new(Id::unique("save-format")).show(ui.ctx(), |ui| {
                    ui.set_width(420.);
                    ui.heading("另存为");
                    for (single, title) in [
                        (false, "工作簿 · 包含所有工作表"),
                        (true, "仅导出当前工作表的值，不保留公式和样式"),
                    ] {
                        ui.label(title);
                        Grid::new(("formats", single))
                            .num_columns(2)
                            .show(ui, |ui| {
                                for (i, &(ext, name)) in table_io::OUTPUT
                                    .iter()
                                    .filter(|(ext, _)| table_io::single(ext) == single)
                                    .enumerate()
                                {
                                    let text = format!("{}  ·  .{ext}", name);
                                    if ui
                                        .add_sized(
                                            [205., 28.],
                                            Button::selectable(ext == preferred, text),
                                        )
                                        .clicked()
                                    {
                                        format = Some(ext)
                                    }
                                    if i % 2 == 1 {
                                        ui.end_row()
                                    }
                                }
                            });
                        ui.separator();
                    }
                    ui.small("不运行或另存 VBA 宏。请保留原始文件。");
                    if ui.button("取消").clicked() {
                        ui.close()
                    }
                });
                self.choosing = !modal.should_close() && format.is_none();
                save = format.is_some();
            }
            if save && let Some(path) = s.save(format)? {
                self.remember(path)
            }
        }
        if !self.error.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(kit::ACCENT, &self.error);
                if ui.button("关闭提示").clicked() {
                    self.error.clear()
                }
            });
        }
        if self.home {
            return self.dashboard(ui);
        }
        if let Some(s) = &mut self.session {
            let panel = kit::glass();
            panel
                .show(ui, |ui| {
                    let size = ui.available_size();
                    ui.set_min_size(size);
                    ui.push_id(self.epoch, |ui| s.show(ui)).inner
                })
                .inner?;
        }
        Ok(())
    }
}
impl eframe::App for Office {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.draw(ui);
        chrome::resize(ui.ctx());
    }
}
impl Office {
    fn draw(&mut self, ui: &mut Ui) {
        CentralPanel::default()
            .frame(Frame::NONE.fill(kit::BG))
            .show(ui, |ui| {
                kit::backdrop(ui);
                Frame::NONE.inner_margin(8).show(ui, |ui| {
                    if let Err(err) = self.workspace(ui) {
                        self.error = format!("{err:#}")
                    }
                });
            });
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let logo = image::load_from_memory(include_bytes!("../assets/nk.webp"))?.to_rgba8();
    let (width, height) = logo.dimensions();
    let brand = ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &logo);
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("studio.nkg.office")
            .with_decorations(false)
            .with_inner_size([1190., 780.])
            .with_min_inner_size([680., 480.])
            .with_icon(IconData {
                width,
                height,
                rgba: logo.into_raw(),
            }),
        ..Default::default()
    };
    eframe::run_native(
        "NKG Office",
        options,
        Box::new(move |cc| {
            let mut office = Office::new(&cc.egui_ctx, brand);
            if let Some(state) = &cc.wgpu_render_state {
                kit::enable_frost(&cc.egui_ctx, state)
            }
            if let Some(path) = std::env::args_os().nth(1)
                && let Err(e) = office.open(path.into())
            {
                office.error = e.to_string()
            }
            Ok(Box::new(office))
        }),
    )?;
    Ok(())
}
