use crate::{View, package::*};
use anyhow::{Context as _, Result};
use eframe::egui::*;
use nkg_ui as kit;
use roxmltree::{Document, Node};
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const STYLES: [&str; 5] = ["正文", "标题 1", "标题 2", "项目符号", "编号"];
const ALIGN: [&str; 3] = ["left", "center", "right"];

#[derive(Default, Clone, PartialEq)]
pub struct Block {
    pub body: String,
    pub style: usize,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: usize,
    pub pic: Option<Picture>,
}
fn val<'a>(n: Node<'a, '_>, key: &str) -> &'a str {
    find(n, key)
        .and_then(|n| n.attribute((W, "val")))
        .unwrap_or_default()
}
pub fn open(bytes: &[u8]) -> Result<Vec<Block>> {
    let parts = unpack(bytes)?;
    let file = "word/document.xml";
    let rel = links(&parts, file)?;
    let doc = Document::parse(xml(&parts, file)?)?;
    let mut blocks = vec![];
    for p in doc
        .descendants()
        .filter(|n| n.has_tag_name("p") && n.tag_name().namespace() == Some(W))
    {
        let style = match val(p, "pStyle") {
            "Heading1" | "1" | "Title" => 1,
            "Heading2" | "2" => 2,
            _ => match val(p, "numId") {
                "" | "0" => 0,
                "2" => 4,
                _ => 3,
            },
        };
        let enabled = |tag| {
            find(p, tag)
                .is_some_and(|n| !matches!(n.attribute((W, "val")), Some("0" | "false" | "none")))
        };
        let b = Block {
            body: text(p),
            style,
            bold: enabled("b"),
            italic: enabled("i"),
            underline: enabled("u"),
            align: ALIGN.iter().position(|a| *a == val(p, "jc")).unwrap_or(0),
            pic: None,
        };
        let mut images = p
            .descendants()
            .filter(|n| n.has_tag_name("drawing"))
            .filter_map(|n| picture(n, &parts, &rel))
            .peekable();
        if !b.body.is_empty() || images.peek().is_none() {
            blocks.push(b)
        }
        for pic in images {
            blocks.push(Block {
                pic: Some(pic),
                ..Default::default()
            })
        }
    }
    if blocks.is_empty() {
        blocks.push(Block::default())
    }
    Ok(blocks)
}
pub fn save(blocks: &[Block]) -> Result<Vec<u8>> {
    let mut p = unpack(include_bytes!("../assets/base.docx"))?;
    let mut content = String::new();
    for (i, b) in blocks.iter().enumerate() {
        let idx = i + 1;
        if let Some(pic) = &b.pic {
            let target = pic.write(&mut p, "word", idx);
            append(
                &mut p,
                "word/_rels/document.xml.rels",
                "</Relationships>",
                &format!(r#"<Relationship Id="img{idx}" Type="{REL}/image" Target="{target}"/>"#),
            )?;
            let w = 5_000_000f32.min(7_000_000. * pic.ratio) as u32;
            let h = (w as f32 / pic.ratio) as u32;
            content.push_str(&format!(r#"<w:p><w:r><w:drawing><wp:inline xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:r="{REL}"><wp:extent cx="{w}" cy="{h}"/><wp:docPr id="{idx}" name="Picture {idx}"/><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic><pic:nvPicPr><pic:cNvPr id="{idx}" name="Image"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="img{idx}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p>"#));
            continue;
        }
        let style = match b.style {
            1 | 2 => format!(r#"<w:pStyle w:val="Heading{}"/>"#, b.style),
            3 | 4 => format!(
                r#"<w:numPr><w:ilvl w:val="0"/><w:numId w:val="{}"/></w:numPr>"#,
                b.style - 2
            ),
            _ => String::new(),
        };
        let mut props = String::new();
        if b.bold {
            props.push_str("<w:b/>")
        }
        if b.italic {
            props.push_str("<w:i/>")
        }
        if b.underline {
            props.push_str(r#"<w:u w:val="single"/>"#)
        }
        let runs = b
            .body
            .split('\n')
            .map(|line| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(line)))
            .collect::<Vec<_>>()
            .join("<w:br/>");
        content.push_str(&format!(r#"<w:p><w:pPr>{style}<w:jc w:val="{}"/></w:pPr><w:r><w:rPr>{props}</w:rPr>{runs}</w:r></w:p>"#,ALIGN[b.align]));
    }
    let mut base = xml(&p, "word/document.xml")?.to_owned();
    let start = base.find("<w:body>").context("模板缺少正文")? + 8;
    let end = base.find("<w:sectPr>").context("模板缺少节")?;
    base.replace_range(start..end, &content);
    p.insert("word/document.xml".into(), base.into_bytes());
    pack(p)
}
pub fn ui(ui: &mut Ui, blocks: &mut Vec<Block>, v: &mut View) -> Result<()> {
    v.page = v.page.min(blocks.len() - 1);
    let mut insert = false;
    let mut action = None;
    ui.horizontal_wrapped(|ui| {
        let b = &mut blocks[v.page];
        ui.add_enabled_ui(b.pic.is_none(), |ui| {
            ComboBox::from_id_salt("style")
                .selected_text(STYLES[b.style])
                .show_ui(ui, |ui| {
                    for (i, t) in STYLES.iter().enumerate() {
                        ui.selectable_value(&mut b.style, i, *t);
                    }
                });
            ui.toggle_value(&mut b.bold, RichText::new("B").strong())
                .on_hover_text("加粗");
            ui.toggle_value(&mut b.italic, RichText::new("I").italics())
                .on_hover_text("斜体");
            ui.toggle_value(&mut b.underline, RichText::new("U").underline())
                .on_hover_text("下划线");
            for (i, t) in ["居左", "居中", "居右"].iter().enumerate() {
                ui.selectable_value(&mut b.align, i, *t);
            }
        });
        ui.separator();
        insert = ui.button("＋ 段落").clicked();
        if ui.button("插入图片").clicked() {
            action = Some(1)
        }
        if ui
            .add_enabled(blocks.len() > 1, Button::new("删除段落"))
            .clicked()
        {
            action = Some(2)
        }
    });
    if action == Some(2) {
        blocks.remove(v.page);
        v.page = v.page.min(blocks.len() - 1)
    }
    if action == Some(1)
        && let Some(pic) = Picture::pick()?
    {
        v.page += 1;
        blocks.insert(
            v.page,
            Block {
                pic: Some(pic),
                ..Default::default()
            },
        );
    }
    if insert {
        v.page += 1;
        blocks.insert(v.page, Block::default());
    }
    ui.separator();
    kit::fade_scrollbars(ui, |ui| {
        kit::scroll("word").show(ui, |ui| {
            let w = ui.available_width().min(812.);
            ui.horizontal_top(|ui| {
                ui.add_space(((ui.available_width() - w) / 2.).max(0.));
                Frame::new()
                    .fill(Color32::WHITE)
                    .inner_margin(46)
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(w - 100.);
                            ui.set_min_height(980.);
                            ui.visuals_mut().text_cursor.stroke.color = Color32::BLACK;
                            let mut number = 0;
                            for (i, b) in blocks.iter_mut().enumerate() {
                                let width = ui.available_width();
                                let response = if let Some(pic) = &b.pic {
                                    let size = vec2(width, width / pic.ratio);
                                    let (rect, res) = ui.allocate_exact_size(size, Sense::click());
                                    pic.draw(ui, rect);
                                    res
                                } else {
                                    let font = FontId::proportional(match b.style {
                                        1 => 29.,
                                        2 => 22.,
                                        _ => 16.,
                                    });
                                    let color = if matches!(b.style, 1 | 2) {
                                        Color32::from_rgb(31, 68, 113)
                                    } else {
                                        Color32::from_gray(33)
                                    };
                                    let marker = match b.style {
                                        3 => "•".to_owned(),
                                        4 => {
                                            number += 1;
                                            format!("{number}.")
                                        }
                                        _ => {
                                            number = 0;
                                            String::new()
                                        }
                                    };
                                    let mut lay = |ui: &Ui, s: &dyn TextBuffer, wrap: f32| {
                                        let mut job = text::LayoutJob::default();
                                        job.wrap.max_width = wrap;
                                        let strong = b.bold || matches!(b.style, 1 | 2);
                                        job.append(
                                            s.as_str(),
                                            0.,
                                            TextFormat {
                                                background: if v
                                                    .find
                                                    .matches(crate::find::Hit(i, 0, 0))
                                                {
                                                    Color32::from_rgb(255, 237, 168)
                                                } else {
                                                    Color32::TRANSPARENT
                                                },
                                                font_id: font.clone(),
                                                color,
                                                italics: b.italic,
                                                underline: if b.underline {
                                                    Stroke::new(1., color)
                                                } else {
                                                    Stroke::NONE
                                                },
                                                extra_letter_spacing: if strong {
                                                    0.55
                                                } else {
                                                    0.
                                                },
                                                ..Default::default()
                                            },
                                        );
                                        ui.fonts_mut(|f| f.layout_job(job))
                                    };
                                    ui.horizontal_top(|ui| {
                                        if !marker.is_empty() {
                                            ui.label(RichText::new(marker).size(16.).color(color));
                                        }
                                        let output = TextEdit::multiline(&mut b.body)
                                            .id_salt(("block", i))
                                            .desired_rows(1)
                                            .frame(Frame::NONE)
                                            .font(font.clone())
                                            .text_color(color)
                                            .hint_text(if i == 0 {
                                                "在此开始写作…"
                                            } else {
                                                "新段落"
                                            })
                                            .align(
                                                [
                                                    Align2::LEFT_TOP,
                                                    Align2::CENTER_TOP,
                                                    Align2::RIGHT_TOP,
                                                ][b.align],
                                            )
                                            .desired_width(ui.available_width())
                                            .layouter(&mut lay)
                                            .show(ui);
                                        if b.bold || matches!(b.style, 1 | 2) {
                                            ui.painter()
                                                .with_clip_rect(output.text_clip_rect)
                                                .galley(
                                                    output.galley_pos + vec2(0.65, 0.),
                                                    output.galley,
                                                    color,
                                                );
                                        }
                                        let r = output.response.response;
                                        if insert && v.page == i {
                                            r.request_focus();
                                            r.scroll_to_me(None)
                                        }
                                        r
                                    })
                                    .inner
                                };
                                if response.clicked()
                                    || response.gained_focus()
                                    || response.changed()
                                {
                                    v.page = i
                                }
                                if v.page == i {
                                    if v.reveal {
                                        response.scroll_to_me(Some(Align::Center));
                                    }
                                    let left = response.rect.left() - 10.;
                                    ui.painter().vline(
                                        left,
                                        response.rect.y_range(),
                                        Stroke::new(2., kit::ACCENT),
                                    );
                                }
                                ui.add_space(5.);
                            }
                        })
                    });
            });
        })
    });
    Ok(())
}
