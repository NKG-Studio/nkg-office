use crate::View;
use anyhow::{Context as _, Result, ensure};
use eframe::egui::*;
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use nkg_ui as kit;
use std::{collections::HashMap, fmt::Write, sync::Arc};

#[derive(Clone, PartialEq)]
pub struct Page {
    pub data: Arc<Vec<u8>>,
    pub number: usize,
    pub turns: u8,
    pub lines: Vec<Vec<Pos2>>,
}
impl Page {
    pub fn blank() -> Self {
        Self {
            data: Default::default(),
            number: 0,
            turns: 0,
            lines: vec![],
        }
    }
}
pub fn open(data: Vec<u8>) -> Result<Vec<Page>> {
    let doc = Document::load_mem(&data)?;
    ensure!(!doc.is_encrypted(), "暂不支持加密 PDF");
    let data = Arc::new(data);
    let count = doc.get_pages().len();
    ensure!(count > 0, "PDF 没有页面");
    Ok((0..count)
        .map(|number| Page {
            data: data.clone(),
            number,
            ..Page::blank()
        })
        .collect())
}
fn rotate(mut p: Pos2, turns: u8) -> Pos2 {
    for _ in 0..turns % 4 {
        p = pos2(1. - p.y, p.x)
    }
    p
}
// Inheritable page properties must travel with each page when replacing its parent.
fn detach(doc: &Document, id: ObjectId) -> Result<Dictionary> {
    let mut page = doc.get_dictionary(id)?.clone();
    let mut parent = page.remove(b"Parent");
    for _ in 0..64 {
        let Some(Object::Reference(id)) = parent else {
            break;
        };
        let tree = doc.get_dictionary(id)?;
        for key in ["Resources", "CropBox", "MediaBox", "Rotate"] {
            if !page.has(key.as_bytes())
                && let Ok(v) = tree.get(key.as_bytes())
            {
                page.set(key, v.clone())
            }
        }
        parent = tree.get(b"Parent").ok().cloned();
    }
    Ok(page)
}
fn rect(doc: &Document, page: &Dictionary) -> Result<[f32; 4]> {
    let value = page.get(b"CropBox").or_else(|_| page.get(b"MediaBox"))?;
    let values = doc.dereference(value)?.1.as_array()?;
    ensure!(values.len() == 4, "PDF 页面边界错误");
    let mut result = [0.; 4];
    for (i, val) in values.iter().enumerate() {
        result[i] = doc.dereference(val)?.1.as_float()?
    }
    Ok(result)
}
pub fn save(pages: &[Page]) -> Result<Vec<u8>> {
    ensure!(!pages.is_empty(), "请保留至少一页");
    let mut out = Document::with_version("1.7");
    let tree = out.new_object_id();
    let mut sources: HashMap<*const Vec<u8>, Vec<ObjectId>> = HashMap::new();
    let mut kids = vec![];
    for page in pages {
        let mut obj = if page.data.is_empty() {
            dictionary! {"Type"=>"Page","MediaBox"=>vec![0.into(),0.into(),595.into(),842.into()],"Resources"=>dictionary!{}}
        } else {
            let key = Arc::as_ptr(&page.data);
            if let std::collections::hash_map::Entry::Vacant(e) = sources.entry(key) {
                let mut src = Document::load_mem(&page.data)?;
                src.renumber_objects_with(out.max_id + 1);
                e.insert(src.get_pages().into_values().collect());
                out.max_id = src.max_id;
                out.objects.extend(src.objects);
            }
            let id = *sources[&key].get(page.number).context("PDF 页码超出范围")?;
            detach(&out, id)?
        };
        let turns = obj
            .get(b"Rotate")
            .ok()
            .and_then(|o| out.dereference(o).ok()?.1.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360)
            .div_euclid(90) as u8;
        obj.set("Rotate", i64::from((turns + page.turns) % 4) * 90);
        obj.set("Parent", tree);
        let bounds = rect(&out, &obj)?;
        let id = out.add_object(obj);
        kids.push(Object::Reference(id));
        if !page.lines.is_empty() {
            let [x0, y0, x1, y1] = bounds;
            let w = x1 - x0;
            let h = y1 - y0;
            let mut ops = format!("q 0.86 0.16 0.12 RG 1 J 1 j {:.3} w\n", w.min(h) / 300.);
            for line in &page.lines {
                for (i, &point) in line.iter().enumerate() {
                    let p = rotate(point, 4 - turns);
                    writeln!(
                        ops,
                        "{:.3} {:.3} {}",
                        x0 + w * p.x,
                        y1 - h * p.y,
                        if i == 0 { "m" } else { "l" }
                    )?;
                }
                ops.push_str("S\n");
            }
            ops.push_str("Q\n");
            out.add_page_contents(id, ops.into_bytes())?;
        }
    }
    out.objects.insert(
        tree,
        dictionary! {"Type"=>"Pages","Count"=>kids.len()as i64,"Kids"=>kids}.into(),
    );
    let catalog = out.add_object(dictionary! {"Type"=>"Catalog","Pages"=>tree});
    out.trailer.set("Root", catalog);
    out.prune_objects();
    let mut bytes = Vec::new();
    out.save_to(&mut bytes)?;
    Ok(bytes)
}
pub fn bitmap(page: &Page) -> Result<ColorImage> {
    if page.data.is_empty() {
        let size = if page.turns % 2 == 0 {
            [595, 842]
        } else {
            [842, 595]
        };
        return Ok(ColorImage::filled(size, Color32::WHITE));
    }
    let pdf = hayro::hayro_syntax::Pdf::new(page.data.as_ref().clone())
        .map_err(|e| anyhow::anyhow!("PDF 解析失败 {e:?}"))?;
    let src = pdf.pages().get(page.number).context("找不到 PDF 页面")?;
    let (w, h) = src.render_dimensions();
    ensure!(
        w > 0. && h > 0. && w.is_finite() && h.is_finite(),
        "无效的页面尺寸"
    );
    let scale = 2000. / w.max(h);
    let pixmap = hayro::render(
        src,
        &hayro::RenderCache::new(),
        &Default::default(),
        &Default::default(),
        &hayro::PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: hayro::vello_cpu::color::palette::css::WHITE,
        },
    );
    let image = image::RgbaImage::from_raw(
        pixmap.width() as u32,
        pixmap.height() as u32,
        pixmap.data_as_u8_slice().to_vec(),
    )
    .context("无法渲染页面")?;
    let image = match page.turns {
        1 => image::imageops::rotate90(&image),
        2 => image::imageops::rotate180(&image),
        3 => image::imageops::rotate270(&image),
        _ => image,
    };
    Ok(ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    ))
}
pub struct Preview {
    data: Arc<Vec<u8>>,
    number: usize,
    turns: u8,
    texture: TextureHandle,
}
impl Preview {
    fn matches(&self, page: &Page) -> bool {
        Arc::ptr_eq(&self.data, &page.data)
            && self.number == page.number
            && self.turns == page.turns
    }
}
pub fn ui(ui: &mut Ui, pages: &mut Vec<Page>, v: &mut View) -> Result<()> {
    let n = pages.len();
    v.page = v.page.min(n - 1);
    ui.horizontal_wrapped(|ui| -> Result<()> {
        if ui.button("上一页").clicked() {
            v.page = v.page.saturating_sub(1)
        }
        let mut index = v.page + 1;
        ui.add(DragValue::new(&mut index).range(1..=n));
        v.page = index - 1;
        ui.label(format!("/ {n}"));
        if ui.button("下一页").clicked() {
            v.page = (v.page + 1).min(n - 1)
        }
        if ui.button("旋转").clicked() {
            pages[v.page].turns = (pages[v.page].turns + 1) % 4
        }
        ui.toggle_value(&mut v.pen, "手写");
        if ui.button("清除笔迹").clicked() {
            pages[v.page].lines.clear()
        }
        ui.label(format!("{:.0}%", v.zoom * 100.));
        kit::slider(ui, &mut v.zoom, 0.4..=2.5);
        ui.separator();
        if ui.add_enabled(v.page > 0, Button::new("前移")).clicked() {
            pages.swap(v.page, v.page - 1);
            v.page -= 1
        } else if ui
            .add_enabled(v.page + 1 < n, Button::new("后移"))
            .clicked()
        {
            pages.swap(v.page, v.page + 1);
            v.page += 1
        } else if ui.button("复制页").clicked() {
            pages.insert(v.page + 1, pages[v.page].clone());
            v.page += 1
        } else if ui.add_enabled(n > 1, Button::new("删除页")).clicked() {
            pages.remove(v.page);
            v.page = v.page.min(n - 2)
        } else if ui.button("＋ 空白页").clicked() {
            pages.insert(v.page + 1, Page::blank());
            v.page += 1
        } else if ui.button("合并").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .pick_file()
        {
            let other = open(std::fs::read(path)?)?;
            pages.extend(other);
            v.page = n;
        } else if ui.button("提取本页").clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("PDF", &["pdf"])
                .set_file_name(format!("第{}页.pdf", v.page + 1))
                .save_file()
        {
            crate::write_file(&path, &save(&pages[v.page..=v.page])?)?
        }
        Ok(())
    })
    .inner?;
    ui.separator();
    let page = &mut pages[v.page];
    if !v.preview.as_ref().is_some_and(|p| p.matches(page)) {
        let bitmap = bitmap(page)?;
        v.preview = Some(Preview {
            data: page.data.clone(),
            number: page.number,
            turns: page.turns,
            texture: ui.ctx().load_texture("PDF", bitmap, TextureOptions::LINEAR),
        });
    }
    let tex = &v.preview.as_ref().unwrap().texture;
    kit::fade_scrollbars(ui, |ui| {
        let mut area = ScrollArea::both().id_salt(("pdf", v.page));
        if v.reveal {
            area = area.scroll_offset(Vec2::ZERO);
        }
        area.auto_shrink([false; 2])
            .scroll_source(scroll_area::ScrollSource {
                drag: if v.pen {
                    scroll_area::DragScroll::Never
                } else {
                    scroll_area::DragScroll::Always
                },
                ..Default::default()
            })
            .show(ui, |ui| {
                let width = ui.available_width().min(820.) * v.zoom;
                let size = vec2(width, width / tex.aspect_ratio());
                let (total, _) = ui.allocate_exact_size(
                    vec2(ui.available_width().max(width), size.y),
                    Sense::hover(),
                );
                let rect = Rect::from_center_size(total.center(), size);
                ui.painter().image(
                    tex.id(),
                    rect,
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
                let hit = ui.interact(
                    rect,
                    ui.scope_id().with("pen"),
                    if v.pen { Sense::drag() } else { Sense::hover() },
                );
                if v.pen
                    && hit.dragged()
                    && let Some(pos) = hit.interact_pointer_pos()
                {
                    if hit.drag_started() || page.lines.is_empty() {
                        page.lines.push(vec![])
                    }
                    let norm = (rect.clamp(pos) - rect.min) / size;
                    page.lines
                        .last_mut()
                        .unwrap()
                        .push(rotate(norm.to_pos2(), 4 - page.turns));
                }
                for line in &page.lines {
                    let points = line
                        .iter()
                        .map(|&p| rect.min + rotate(p, page.turns).to_vec2() * size)
                        .collect();
                    ui.painter().add(Shape::line(
                        points,
                        Stroke::new(size.x.min(size.y) / 300., Color32::from_rgb(219, 41, 31)),
                    ));
                }
            })
    });
    Ok(())
}
