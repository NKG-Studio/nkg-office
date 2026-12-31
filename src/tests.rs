use super::*;
use crate::{
    formula::{address, col, display},
    sheet::{Cell, Sheet},
};
use std::sync::Arc;

#[test]
fn calculations() {
    assert_eq!(
        address(&format!("{}1048576", col(16383))),
        Some((16383, 1048575))
    );
    assert_eq!(address("XFE1"), None);
    let mut cells = sheet::Cells::default();
    for (i, s) in [
        "4",
        "2",
        "=AVERAGE(A1:A2)*2+1",
        "=SUM(A1:A3)",
        "=A6",
        "=A5",
        "=SUM(A1:XFD1000000)",
        "=1/0",
        "=MAX($A$1:A2)+COUNT(A1:A2)",
    ]
    .iter()
    .enumerate()
    {
        cells.insert(
            (0, i as u32),
            Cell {
                raw: s.to_string(),
                ..Default::default()
            },
        );
    }
    for (i, expected) in [
        "4", "2", "7", "13", "#CYCLE!", "#CYCLE!", "#LIMIT!", "#DIV/0!", "6",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(display(&cells, (0, i as u32)), *expected);
    }
}
fn book() -> Doc {
    let mut s = Sheet::new(1);
    let cells = Arc::make_mut(&mut s.cells);
    cells.insert(
        (2, 2),
        Cell {
            raw: "22".into(),
            bold: true,
            fill: Some([127, 225, 121]),
            ..Default::default()
        },
    );
    cells.insert(
        (3, 2),
        Cell {
            raw: "=C3*2".into(),
            ..Default::default()
        },
    );
    cells.insert(
        (4, 3),
        Cell {
            raw: "'=1+1".into(),
            ..Default::default()
        },
    );
    Doc::Book(vec![s, Sheet::new(2)])
}
#[test]
fn xlsx_independent_reader() -> Result<()> {
    use calamine::Reader;
    let data = book().encode()?;
    let mut workbook = calamine::Xlsx::new(std::io::Cursor::new(data.clone()))?;
    assert_eq!(workbook.sheet_names().len(), 2);
    assert_eq!(
        workbook
            .worksheet_formula("Sheet1")?
            .get_value((2, 3))
            .unwrap(),
        "C3*2"
    );
    let sheets = sheet::open(&data)?;
    let cells = &sheets[0].cells;
    assert!(cells[&(2, 2)].bold);
    assert_eq!(cells[&(2, 2)].fill, Some([127, 225, 121]));
    assert_eq!(display(cells, (3, 2)), "44");
    assert_eq!(display(cells, (4, 3)), "=1+1");
    Ok(())
}
fn photo() -> package::Picture {
    let mut out = std::io::Cursor::new(vec![]);
    image::load_from_memory(include_bytes!("../assets/nk.webp"))
        .unwrap()
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    package::Picture::new(out.into_inner()).unwrap()
}
fn word_doc() -> Doc {
    Doc::Word(vec![
        word::Block {
            body: "标题 <NKG> & Office".into(),
            style: 1,
            bold: true,
            ..Default::default()
        },
        word::Block {
            body: "第一行\n第二行".into(),
            align: 1,
            style: 4,
            italic: true,
            underline: true,
            ..Default::default()
        },
        word::Block {
            pic: Some(photo()),
            ..Default::default()
        },
    ])
}
fn deck() -> Doc {
    let mut a = slides::Slide::default();
    a.items[0].body = "季度回顾 & 分析".into();
    let mut b = slides::Slide {
        bg: [170, 180, 230],
        ..Default::default()
    };
    b.items[1].pic = Some(photo());
    b.items[0].body = "第二页".into();
    Doc::Slides(vec![a, b])
}
#[test]
fn docx_roundtrip() -> Result<()> {
    let blocks = word::open(&word_doc().encode()?)?;
    assert_eq!(blocks.len(), 3);
    assert_eq!(blocks[0].body, "标题 <NKG> & Office");
    assert!(blocks[0].bold);
    assert_eq!(blocks[1].body, "第一行\n第二行");
    assert_eq!(blocks[1].style, 4);
    assert!(blocks[1].italic && blocks[1].underline);
    assert!(blocks[2].pic.is_some());
    Ok(())
}
#[test]
fn pptx_roundtrip() -> Result<()> {
    let s = slides::open(&deck().encode()?)?;
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].items[0].body, "季度回顾 & 分析");
    assert_eq!(s[1].bg, [170, 180, 230]);
    assert!(s[1].items[1].pic.is_some());
    assert_eq!(s[1].items[0].size, 42.);
    Ok(())
}
fn ink_pdf() -> Doc {
    let mut first = pdf::Page::blank();
    first.turns = 1;
    first.lines = vec![vec![pos2(0.25, 0.5), pos2(0.75, 0.75)]];
    Doc::Pdf(vec![first, pdf::Page::blank()])
}
#[test]
fn pdf_pixels_and_merge() -> Result<()> {
    let mut pages = pdf::open(ink_pdf().encode()?)?;
    let img = pdf::bitmap(&pages[0])?;
    assert!(img.width() > img.height());
    let x = (img.width() as f32 * 0.375) as usize;
    let y = img.height() / 2;
    let pixel = img[(x, y)];
    assert!(pixel.g() < 100, "{pixel:?}");
    let more = pdf::open(pdf::save(&pages[1..])?)?;
    pages.splice(0..0, more);
    pages[1].turns = 2;
    let saved = pdf::save(&pages)?;
    let reopened = pdf::open(saved)?;
    assert_eq!(reopened.len(), 3);
    let extracted = pdf::open(pdf::save(&reopened[1..2])?)?;
    assert_eq!(extracted.len(), 1);
    let image = pdf::bitmap(&extracted[0])?;
    assert!(image.width() > image.height());
    assert!(image[(image.width() - x, image.height() / 2)].g() < 100);
    Ok(())
}
#[test]
fn atomic_file_replace() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("工作表.xlsx");
    write_file(&path, b"old")?;
    write_file(&path, &book().encode()?)?;
    assert_eq!(sheet::open(&std::fs::read(path)?)?.len(), 2);
    Ok(())
}
#[test]
fn external_documents() -> Result<()> {
    let book = sheet::open(include_bytes!("../tests/fixtures/external.xlsx"))?;
    assert_eq!(display(&book[0].cells, (3, 2)), "7");
    let blocks = word::open(include_bytes!("../tests/fixtures/external.docx"))?;
    assert_eq!(blocks[0].body, "NKG");
    assert_eq!(blocks[1].body, "Hello");
    let slides = slides::open(include_bytes!("../tests/fixtures/external.pptx"))?;
    assert_eq!(slides[0].items[0].body, "NKG");
    let pages = pdf::open(include_bytes!("../tests/fixtures/external.pdf").to_vec())?;
    assert_eq!(pages.len(), 1);
    assert!(!pdf::save(&pages)?.is_empty());
    Ok(())
}

#[test]
fn clickable_cards_and_undo() {
    let ctx = Context::default();
    let mut office = Office::new(&ctx, ColorImage::filled([24, 24], Color32::WHITE));
    let mut t = 0.;
    let mut frame = |office: &mut Office, events: Vec<Event>| {
        t += 0.05;
        let mut out = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(680., 550.))),
                time: Some(t),
                events,
                ..Default::default()
            },
            |ui| office.draw(ui),
        );
        out.textures_delta.clear();
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                Shape::Text(text) => {
                    Some((text.galley.text().to_string(), text.pos + vec2(3., 3.)))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for k in 0..4 {
        office.home = true;
        frame(&mut office, vec![]);
        let labels = frame(&mut office, vec![]);
        let pos = labels
            .iter()
            .find(|(label, _)| label == NAMES[k])
            .unwrap_or_else(|| panic!("{labels:?}"))
            .1;
        assert!(pos.x < 680. && pos.y < 550., "{labels:?}");
        for pressed in [true, false] {
            frame(
                &mut office,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(!office.home, "{labels:?}");
        assert_eq!(office.session.as_ref().unwrap().doc.kind(), k);
        if k == 0 {
            frame(&mut office, vec![Event::Paste("1\t2\n=SUM(A1:B1)".into())]);
            let s = office.session.as_mut().unwrap();
            assert!(s.dirty);
            let Doc::Book(b) = &s.doc else { unreachable!() };
            assert_eq!(display(&b[0].cells, (0, 1)), "3");
            s.undo(false);
            assert!(s.doc == Doc::new(0));
            s.undo(true);
            assert!(s.doc != Doc::new(0));
            s.dirty = false;
        }
    }
}

#[test]
fn invalid_files_fail() {
    for ext in EXT {
        assert!(Doc::read(ext, b"damaged file".to_vec()).is_err())
    }
}
#[test]
fn headless_workspace() {
    let ctx = Context::default();
    let mut office = Office::new(&ctx, ColorImage::filled([24, 24], Color32::WHITE));
    let mut t = 0.;
    for doc in [
        None,
        Some(book()),
        Some(deck()),
        Some(ink_pdf()),
        Some(word_doc()),
    ] {
        if let Some(d) = doc {
            office.replace(Session::new(d, None))
        }
        for width in [1190., 680.] {
            for _ in 0..2 {
                t += 1. / 60.;
                let mut frame = ctx.run_ui(
                    RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 620.))),
                        time: Some(t),
                        ..Default::default()
                    },
                    |ui| office.draw(ui),
                );
                frame.textures_delta.clear();
                assert!(!frame.shapes.is_empty());
                assert!(office.error.is_empty(), "{}", office.error);
            }
        }
    }
}

#[test]
#[ignore = "Write samples for external readers to target/samples"]
fn samples() -> Result<()> {
    let dir = Path::new("target/samples");
    std::fs::create_dir_all(dir)?;
    for doc in [book(), deck(), ink_pdf(), word_doc()] {
        write_file(
            &dir.join(format!("test.{}", EXT[doc.kind()])),
            &doc.encode()?,
        )?
    }
    Ok(())
}
