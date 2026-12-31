//! Office Open XML parts are read in memory. Never extract paths or fetch external relationships.
use anyhow::{Context, Result, ensure};
use eframe::egui::*;
use roxmltree::{Document, Node};
use std::{
    collections::BTreeMap,
    io::{Cursor, Read, Write},
    sync::{Arc, OnceLock},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

pub type Parts = BTreeMap<String, Vec<u8>>;
pub type Links = BTreeMap<String, String>;
pub const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub fn unpack(bytes: &[u8]) -> Result<Parts> {
    let mut z = ZipArchive::new(Cursor::new(bytes))?;
    let mut parts = Parts::new();
    let mut left = 256 * 1024 * 1024u64;
    ensure!(z.len() < 20000, "文件包含过多部件");
    for i in 0..z.len() {
        let f = z.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name()?.into_owned();
        ensure!(f.size() <= left, "解压后文件超过 256 MiB");
        let mut data = vec![];
        f.take(left + 1).read_to_end(&mut data)?;
        left = left
            .checked_sub(data.len() as u64)
            .context("解压数据过大")?;
        parts.insert(name, data);
    }
    Ok(parts)
}
pub fn pack(parts: Parts) -> Result<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in parts {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(&data)?;
    }
    Ok(zip.finish()?.into_inner())
}
pub fn xml<'a>(p: &'a Parts, key: &str) -> Result<&'a str> {
    Ok(std::str::from_utf8(
        p.get(key).with_context(|| format!("缺少 {key}"))?,
    )?)
}
pub fn append(p: &mut Parts, key: &str, marker: &str, new: &str) -> Result<()> {
    let s = xml(p, key)?;
    ensure!(s.contains(marker), "无效的模板 {key}");
    p.insert(
        key.to_string(),
        s.replacen(marker, &format!("{new}{marker}"), 1)
            .into_bytes(),
    );
    Ok(())
}
pub fn escape(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
pub fn links(p: &Parts, path: &str) -> Result<Links> {
    let (dir, filename) = path.rsplit_once('/').context("无效的部件路径")?;
    let key = format!("{dir}/_rels/{filename}.rels");
    let mut result = Links::new();
    if !p.contains_key(&key) {
        return Ok(result);
    }
    for r in Document::parse(xml(p, &key)?)?
        .descendants()
        .filter(|n| n.has_tag_name("Relationship"))
    {
        if r.attribute("TargetMode") == Some("External") {
            continue;
        }
        let Some(t) = r.attribute("Target") else {
            continue;
        };
        let mut v: Vec<_> = if t.starts_with('/') {
            vec![]
        } else {
            dir.split('/').collect()
        };
        for part in t.split('/') {
            match part {
                ".." => {
                    v.pop();
                }
                "." | "" => {}
                _ => v.push(part),
            }
        }
        result.insert(r.attribute("Id").unwrap_or_default().into(), v.join("/"));
    }
    Ok(result)
}
pub fn find<'a, 'b>(n: Node<'a, 'b>, tag: &str) -> Option<Node<'a, 'b>> {
    n.descendants().find(|c| c.has_tag_name(tag))
}
pub fn text(n: Node) -> String {
    let mut s = String::new();
    for item in n.descendants().filter(Node::is_element) {
        match item.tag_name().name() {
            "t" => s.push_str(item.text().unwrap_or_default()),
            "br" | "cr" => s.push('\n'),
            "tab" => s.push('\t'),
            _ => {}
        }
    }
    s
}

#[derive(Clone)]
pub struct Picture {
    pub data: Arc<Vec<u8>>,
    pub ext: &'static str,
    pub ratio: f32,
    texture: Arc<OnceLock<TextureHandle>>,
}
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.data, &other.data)
    }
}
impl Picture {
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        let reader = image::ImageReader::new(Cursor::new(&bytes)).with_guessed_format()?;
        let ext = match reader.format() {
            Some(image::ImageFormat::Png) => "png",
            Some(image::ImageFormat::Jpeg) => "jpeg",
            _ => anyhow::bail!("仅支持 PNG 或 JPEG 图片"),
        };
        let (w, h) = reader.into_dimensions()?;
        ensure!(
            w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 32_000_000,
            "图片尺寸过大或无效"
        );
        Ok(Self {
            data: Arc::new(bytes),
            ext,
            ratio: w as f32 / h as f32,
            texture: Default::default(),
        })
    }
    pub fn pick() -> Result<Option<Self>> {
        rfd::FileDialog::new()
            .add_filter("图片", &["png", "jpg", "jpeg"])
            .pick_file()
            .map(|path| Self::new(std::fs::read(path)?))
            .transpose()
    }
    pub fn draw(&self, ui: &Ui, rect: Rect) {
        let tex = self.texture.get_or_init(|| {
            let img = image::load_from_memory(&self.data)
                .unwrap_or_default()
                .thumbnail(2048, 2048)
                .to_rgba8();
            ui.ctx().load_texture(
                "图片",
                ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                ),
                TextureOptions::LINEAR,
            )
        });
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    pub fn write(&self, p: &mut Parts, dir: &str, id: usize) -> String {
        let name = format!("media/nkg{id}.{}", self.ext);
        p.insert(format!("{dir}/{name}"), self.data.as_ref().clone());
        name
    }
}
pub fn picture(n: Node, p: &Parts, rels: &Links) -> Option<Picture> {
    let id = find(n, "blip")?.attribute((REL, "embed"))?;
    Picture::new(p.get(rels.get(id)?)?.clone()).ok()
}
