use crate::{View, package::*};
use anyhow::{Result, ensure};
use eframe::egui::*;
use nkg_ui as kit;
use roxmltree::{Document, Node};

#[derive(Clone, PartialEq)]
pub struct Item {
    pub body: String,
    pub pic: Option<Picture>,
    pub pos: [f32; 4],
    pub size: f32,
    pub bold: bool,
    pub rgb: [u8; 3],
}
#[derive(Clone, PartialEq)]
pub struct Slide {
    pub items: Vec<Item>,
    pub bg: [u8; 3],
}
impl Item {
    fn new(title: bool) -> Self {
        Self {
            body: String::new(),
            pic: None,
            pos: [0.09, if title { 0.32 } else { 0.55 }, 0.82, 0.18],
            size: if title { 42. } else { 24. },
            bold: title,
            rgb: if title { [25, 47, 71] } else { [85, 106, 132] },
        }
    }
}
impl Default for Slide {
    fn default() -> Self {
        Self {
            items: vec![Item::new(true), Item::new(false)],
            bg: [255; 3],
        }
    }
}
fn color(node: Node) -> Option<[u8; 3]> {
    let s = find(find(node, "solidFill")?, "srgbClr")?.attribute("val")?;
    let [_, r, g, b] = u32::from_str_radix(s, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}
fn num(n: Node, key: &str) -> Option<f32> {
    n.attribute(key)?
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite())
}
pub fn open(bytes: &[u8]) -> Result<Vec<Slide>> {
    let p = unpack(bytes)?;
    let file = "ppt/presentation.xml";
    let pres = Document::parse(xml(&p, file)?)?;
    let paths = links(&p, file)?;
    let dim = find(pres.root_element(), "sldSz");
    let width = dim.and_then(|n| num(n, "cx")).unwrap_or(12192000.).max(1.);
    let height = dim.and_then(|n| num(n, "cy")).unwrap_or(6858000.).max(1.);
    let mut slides = vec![];
    for id in pres.descendants().filter(|n| n.has_tag_name("sldId")) {
        let Some(path) = id.attribute((REL, "id")).and_then(|r| paths.get(r)) else {
            continue;
        };
        let rels = links(&p, path)?;
        let doc = Document::parse(xml(&p, path)?)?;
        let bg = find(doc.root_element(), "bg")
            .and_then(color)
            .unwrap_or([255; 3]);
        let mut items = vec![];
        for shape in doc
            .descendants()
            .filter(|n| n.has_tag_name("sp") || n.has_tag_name("pic"))
        {
            let mut item = Item::new(items.is_empty());
            item.pic = picture(shape, &p, &rels);
            if item.pic.is_none() && find(shape, "txBody").is_none() {
                continue;
            }
            item.body = shape
                .descendants()
                .filter(|n| n.has_tag_name("p"))
                .map(text)
                .collect::<Vec<_>>()
                .join("\n");
            if let Some(x) = find(shape, "xfrm")
                && let Some(off) = find(x, "off")
                && let Some(ext) = find(x, "ext")
            {
                item.pos = [
                    (num(off, "x").unwrap_or(0.) / width).clamp(0., 0.97),
                    (num(off, "y").unwrap_or(0.) / height).clamp(0., 0.97),
                    (num(ext, "cx").unwrap_or(width) / width).clamp(0.03, 1.),
                    (num(ext, "cy").unwrap_or(height) / height).clamp(0.03, 1.),
                ]
            }
            if let Some(r) = find(shape, "rPr").or_else(|| find(shape, "defRPr")) {
                item.bold = matches!(r.attribute("b"), Some("1" | "true"));
                if let Some(size) = num(r, "sz") {
                    item.size = (size / 100.).clamp(6., 128.)
                }
                if let Some(rgb) = color(r) {
                    item.rgb = rgb
                }
            }
            items.push(item);
        }
        slides.push(Slide { items, bg })
    }
    ensure!(!slides.is_empty(), "未找到幻灯片");
    Ok(slides)
}
fn rgb(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
pub fn save(slides: &[Slide]) -> Result<Vec<u8>> {
    let mut p = unpack(include_bytes!("../assets/blank.pptx"))?;
    let base = xml(&p, "ppt/slides/slide1.xml")?.to_string();
    let mut media = 0;
    for (i, s) in slides.iter().enumerate() {
        let k = i + 1;
        if k > 1 {
            append(
                &mut p,
                "ppt/presentation.xml",
                "</p:sldIdLst>",
                &format!(r#"<p:sldId id="{}" r:id="slide{k}"/>"#, 255 + k),
            )?;
            append(
                &mut p,
                "ppt/_rels/presentation.xml.rels",
                "</Relationships>",
                &format!(
                    r#"<Relationship Id="slide{k}" Type="{REL}/slide" Target="slides/slide{k}.xml"/>"#
                ),
            )?;
            append(
                &mut p,
                "[Content_Types].xml",
                "</Types>",
                &format!(
                    r#"<Override PartName="/ppt/slides/slide{k}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#
                ),
            )?;
        }
        let mut rels = format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>"#
        );
        if k == 1 {
            rels.push_str(&format!(r#"<Relationship Id="rId2" Type="{REL}/notesSlide" Target="../notesSlides/notesSlide1.xml"/>"#))
        }
        let mut shapes = String::new();
        for (j, item) in s.items.iter().enumerate() {
            let id = j + 2;
            let [x, y, w, h] = item.pos;
            let transform = format!(
                r#"<p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr>"#,
                (x * 12192000.) as i32,
                (y * 6858000.) as i32,
                (w * 12192000.) as i32,
                (h * 6858000.) as i32
            );
            if let Some(pic) = &item.pic {
                media += 1;
                let path = pic.write(&mut p, "ppt", media);
                rels.push_str(&format!(
                    r#"<Relationship Id="img{id}" Type="{REL}/image" Target="../{path}"/>"#
                ));
                shapes.push_str(&format!(r#"<p:pic><p:nvPicPr><p:cNvPr id="{id}" name="Picture {id}"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="img{id}"/><a:stretch><a:fillRect/></a:stretch></p:blipFill>{transform}</p:pic>"#));
            } else {
                let mut body = String::new();
                for line in item.body.split('\n') {
                    body.push_str(&format!(r#"<a:p><a:r><a:rPr sz="{}" b="{}"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p>"#,(item.size*100.)as u32,item.bold as u8,rgb(item.rgb),escape(line)));
                }
                shapes.push_str(&format!(r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Text {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>{transform}<p:txBody><a:bodyPr lIns="0" rIns="0" tIns="0" bIns="0"/><a:lstStyle/>{body}</p:txBody></p:sp>"#));
            }
        }
        rels.push_str("</Relationships>");
        let bg = format!(
            r#"<p:bg><p:bgPr><a:solidFill><a:srgbClr val="{}"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>"#,
            rgb(s.bg)
        );
        let data = base
            .replace("Slide 1", &format!("Slide {k}"))
            .replace("<p:spTree>", &bg)
            .replace("</p:spTree>", &format!("{shapes}</p:spTree>"));
        p.insert(format!("ppt/slides/slide{k}.xml"), data.into_bytes());
        p.insert(
            format!("ppt/slides/_rels/slide{k}.xml.rels"),
            rels.into_bytes(),
        );
    }
    pack(p)
}

fn render(ui: &mut Ui, rect: Rect, slide: &mut Slide, mut edit: Option<&mut View>) {
    ui.painter().rect_filled(
        rect,
        0,
        Color32::from_rgb(slide.bg[0], slide.bg[1], slide.bg[2]),
    );
    for (i, item) in slide.items.iter_mut().enumerate() {
        let [x, y, w, h] = item.pos;
        let r = Rect::from_min_size(
            rect.min + rect.size() * vec2(x, y),
            rect.size() * vec2(w, h),
        );
        if let Some(pic) = &item.pic {
            pic.draw(ui, r)
        } else {
            let painter = ui.painter().with_clip_rect(rect.intersect(r));
            let mut color = Color32::from_rgb(item.rgb[0], item.rgb[1], item.rgb[2]);
            let mut body = item.body.clone();
            if body.is_empty() && edit.is_some() {
                color = Color32::GRAY;
                body = if i == 0 {
                    "单击后在上方编辑标题"
                } else {
                    "单击后在上方编辑文字"
                }
                .into();
            }
            let font = FontId::proportional(item.size * rect.height() / 540.);
            let galley = painter.layout(body, font, color, r.width());
            if item.bold {
                painter.galley(r.min + vec2(0.7, 0.), galley.clone(), color);
            }
            painter.galley(r.min, galley, color);
        }
        if let Some(v) = edit.as_deref_mut() {
            let active = v.object == i;
            let drag = ui
                .interact(r, ui.scope_id().with(("shape", i)), Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab);
            if drag.clicked() || drag.drag_started() {
                v.object = i
            }
            if drag.dragged() {
                let d = drag.drag_delta() / rect.size();
                item.pos[0] = (x + d.x).clamp(0., 1. - w);
                item.pos[1] = (y + d.y).clamp(0., 1. - h);
            }
            ui.painter().rect_stroke(
                r,
                0,
                Stroke::new(
                    1.,
                    if active {
                        kit::ACCENT
                    } else {
                        Color32::from_black_alpha(40)
                    },
                ),
                StrokeKind::Inside,
            );
            if active {
                let grip = Rect::from_center_size(r.right_bottom(), Vec2::splat(12.));
                ui.painter().rect_filled(grip, 2, kit::ACCENT);
                let a = ui
                    .interact(grip, ui.scope_id().with(("size", i)), Sense::drag())
                    .on_hover_cursor(CursorIcon::ResizeNwSe);
                if a.dragged() {
                    let d = a.drag_delta() / rect.size();
                    item.pos[2] = (w + d.x).clamp(0.03, (1. - x).max(0.03));
                    item.pos[3] = (h + d.y).clamp(0.03, (1. - y).max(0.03));
                }
            }
        }
    }
}
pub fn ui(ui: &mut Ui, slides: &mut Vec<Slide>, v: &mut View) -> Result<()> {
    v.page = v.page.min(slides.len() - 1);
    let n = slides.len();
    if v.playing {
        ui.horizontal(|ui| {
            if ui.button("上一页").clicked() || ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
                v.page = v.page.saturating_sub(1)
            }
            ui.label(format!("{} / {}", v.page + 1, n));
            if ui.button("下一页").clicked()
                || ui.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Space))
            {
                v.page = (v.page + 1).min(n - 1)
            }
            if ui.button("退出放映  Esc").clicked() || ui.input(|i| i.key_pressed(Key::Escape))
            {
                v.playing = false
            }
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            if ui.add(kit::primary("＋ 幻灯片")).clicked() {
                v.page += 1;
                slides.insert(v.page, Slide::default());
                v.object = 0
            } else if ui.button("复制").clicked() {
                slides.insert(v.page + 1, slides[v.page].clone());
                v.page += 1
            } else if ui.add_enabled(v.page > 0, Button::new("前移")).clicked() {
                slides.swap(v.page, v.page - 1);
                v.page -= 1
            } else if ui
                .add_enabled(v.page + 1 < n, Button::new("后移"))
                .clicked()
            {
                slides.swap(v.page, v.page + 1);
                v.page += 1
            } else if ui.add_enabled(n > 1, Button::new("删除页")).clicked() {
                slides.remove(v.page);
                v.page = v.page.min(n - 2)
            }
            ui.separator();
            if ui.button("放映").clicked() {
                v.playing = true
            }
        });
        ui.separator();
        Panel::left("slides")
            .exact_size(if ui.available_width() < 860. {
                120.
            } else {
                176.
            })
            .resizable(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                kit::fade_scrollbars(ui, |ui| {
                    kit::scroll("thumbs").show(ui, |ui| {
                        for (i, slide) in slides.iter_mut().enumerate() {
                            let w = ui.available_width() - 8.;
                            let (r, res) =
                                ui.allocate_exact_size(vec2(w, w * 9. / 16.), Sense::click());
                            if v.reveal && v.page == i {
                                res.scroll_to_me(Some(Align::Center));
                            }
                            if res.clicked() {
                                v.page = i;
                                v.object = 0
                            }
                            if ui.is_rect_visible(r) {
                                render(ui, r, slide, None);
                                if v.page == i {
                                    ui.painter().rect_stroke(
                                        r,
                                        0,
                                        Stroke::new(3., kit::ACCENT),
                                        StrokeKind::Inside,
                                    );
                                }
                            }
                            ui.small(format!("第 {} 页", i + 1));
                        }
                    })
                });
            });
        let slide = &mut slides[v.page];
        ui.horizontal_wrapped(|ui| -> Result<()> {
            if ui.button("文本框").clicked() {
                v.object = slide.items.len();
                slide.items.push(Item {
                    pos: [0.1, 0.1, 0.6, 0.2],
                    ..Item::new(false)
                })
            }
            if ui.button("插图").clicked()
                && let Some(pic) = Picture::pick()?
            {
                v.object = slide.items.len();
                let w = (pic.ratio * 0.32).min(0.7);
                slide.items.push(Item {
                    pos: [0.12, 0.15, w, w * 16. / 9. / pic.ratio],
                    pic: Some(pic),
                    ..Item::new(false)
                });
            }
            ui.label("背景");
            ui.color_edit_button_srgb(&mut slide.bg);
            if let Some(item) = slide.items.get_mut(v.object) {
                if item.pic.is_none() {
                    ui.add(
                        DragValue::new(&mut item.size)
                            .range(6.0..=128.)
                            .suffix(" pt"),
                    );
                    ui.toggle_value(&mut item.bold, "加粗");
                    ui.color_edit_button_srgb(&mut item.rgb);
                }
                if ui.button("删除对象").clicked() {
                    slide.items.remove(v.object);
                    v.object = 0
                }
            }
            Ok(())
        })
        .inner?;
        if let Some(item) = slide.items.get_mut(v.object)
            && item.pic.is_none()
        {
            ui.add(
                TextEdit::multiline(&mut item.body)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("输入选中对象的文字")
                    .id_salt((v.page, v.object)),
            );
        }
    }
    let available = ui.available_rect_before_wrap().shrink(12.);
    let w = available.width().min(available.height() * 16. / 9.).max(1.);
    let rect = Rect::from_center_size(available.center(), vec2(w, w * 9. / 16.));
    let page = v.page;
    render(ui, rect, &mut slides[page], (!v.playing).then_some(v));
    Ok(())
}
