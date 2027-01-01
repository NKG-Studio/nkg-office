use super::*;
use crate::{
    find::Hit,
    sheet::{Cell, Sheet},
};
use std::sync::Arc;

#[derive(Debug)]
struct DropFile(PathBuf);
impl DroppedFile for DropFile {
    fn path(&self) -> &Path {
        &self.0
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|e| e.to_string())
    }
}

fn frame(
    ctx: &Context,
    office: &mut Office,
    width: f32,
    events: Vec<Event>,
    files: &[&Path],
) -> Vec<(String, Pos2)> {
    let input = RawInput {
        events,
        dropped_files: files
            .iter()
            .map(|p| Arc::new(DropFile(p.to_path_buf())) as DroppedFileHandle)
            .collect(),
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 600.))),
        ..Default::default()
    };
    let mut out = ctx.run_ui(input, |ui| office.draw(ui));
    // Headless frames do not have a renderer to consume texture updates.
    out.textures_delta.clear();
    out.shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            Shape::Text(t)
                if s.clip_rect
                    .intersects(t.galley.rect.translate(t.pos.to_vec2())) =>
            {
                Some((t.galley.text().into(), t.pos))
            }
            _ => None,
        })
        .collect()
}

fn key(key: Key, modifiers: Modifiers) -> Vec<Event> {
    let key_event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    vec![
        Event::ModifiersChanged(modifiers),
        key_event(true),
        key_event(false),
        Event::ModifiersChanged(Modifiers::NONE),
    ]
}

fn click(ctx: &Context, office: &mut Office, width: f32, pos: Pos2) {
    for pressed in [true, false] {
        frame(
            ctx,
            office,
            width,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
            &[],
        );
    }
}

fn sheet_with(name: &str, data: &[(sheet::Pos, &str)]) -> Sheet {
    let mut sheet = Sheet::new(1);
    sheet.name = name.into();
    for (p, v) in data {
        Arc::make_mut(&mut sheet.cells).insert(
            *p,
            Cell {
                raw: v.to_string(),
                ..Default::default()
            },
        );
    }
    sheet
}

#[test]
fn simultaneous_and_sequential_drops_preserve_dirty_tabs() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = dir.path().join("一.xlsx");
    let b = dir.path().join("二.xlsx");
    let c = dir.path().join("三.xlsx");
    for (file, value) in [(&a, "Alpha"), (&b, "Bravo"), (&c, "Charlie")] {
        write_file(
            file,
            &Doc::Book(vec![sheet_with("Test", &[((0, 0), value)])]).encode()?,
        )?;
    }
    let ctx = Context::default();
    let mut app = Office::new(&ctx, ColorImage::filled([24, 24], Color32::WHITE));
    frame(&ctx, &mut app, 1190., vec![], &[&a]);
    frame(
        &ctx,
        &mut app,
        1190.,
        vec![Event::Paste("changed".into())],
        &[],
    );
    assert!(app.tabs[0].dirty);
    app.tabs[0].view.cell = (4, 7);
    let first = app.tabs[0].id;
    frame(
        &ctx,
        &mut app,
        1190.,
        vec![],
        &[&b, &dir.path().join("missing.xlsx"), &c],
    );
    assert_eq!((app.tabs.len(), app.active), (3, 2));
    assert!(app.error.contains("missing.xlsx"));
    frame(&ctx, &mut app, 1190., vec![], &[&a]);
    assert_eq!((app.tabs.len(), app.active), (3, 0));
    assert!(app.tabs[0].dirty);
    assert_eq!(app.tabs[0].view.cell, (4, 7));
    assert!(app.tabs[1].past.is_empty());
    assert!(app.tabs[2].past.is_empty());
    assert_eq!(first, app.tabs[0].id);
    let Doc::Book(sheets) = &app.tabs[0].doc else {
        unreachable!()
    };
    assert_eq!(sheets[0].cells[&(0, 0)].raw, "changed");
    assert!(tabs::check_destination(&a, &[&a, &b]).is_err());
    assert!(tabs::check_destination(&c, &[&a, &b]).is_ok());
    frame(
        &ctx,
        &mut app,
        1190.,
        key(Key::Tab, Modifiers::COMMAND),
        &[],
    );
    assert_eq!(app.active, 1);
    frame(&ctx, &mut app, 1190., key(Key::W, Modifiers::COMMAND), &[]);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[app.active].path.as_ref(), Some(&c));
    app.close_tab(1);
    app.tabs[0].undo(false);
    let Doc::Book(sheets) = &app.tabs[0].doc else {
        unreachable!()
    };
    assert_eq!(sheets[0].cells[&(0, 0)].raw, "Alpha");
    Ok(())
}

#[test]
fn side_by_side_previews_are_visible_and_isolated() {
    let ctx = Context::default();
    let mut app = Office::new(&ctx, ColorImage::filled([24, 24], Color32::WHITE));
    for value in ["Alpha", "Bravo"] {
        app.add(Session::new(
            Doc::Book(vec![sheet_with("Sheet", &[((0, 0), value)])]),
            None,
        ));
    }
    frame(&ctx, &mut app, 1190., vec![], &[]);
    let labels = frame(&ctx, &mut app, 1190., vec![], &[]);
    let pos = labels.iter().find(|(t, _)| t.ends_with("并排")).unwrap().1;
    click(&ctx, &mut app, 1190., pos + vec2(5., 5.));
    assert_eq!(app.reference, Some(app.tabs[0].id));
    for width in [1190., 680.] {
        let labels = frame(&ctx, &mut app, width, vec![], &[]);
        for (title, right) in [("Alpha", true), ("Bravo", false)] {
            assert!(
                labels.iter().any(|(t, p)| t == title
                    && p.y > 210.
                    && p.x < width
                    && (p.x > width / 2.) == right),
                "{labels:?}"
            );
        }
    }
    frame(&ctx, &mut app, 680., key(Key::F, Modifiers::COMMAND), &[]);
    frame(
        &ctx,
        &mut app,
        680.,
        vec![Event::Paste("Bravo".into())],
        &[],
    );
    let labels = frame(&ctx, &mut app, 680., vec![], &[]);
    assert!(
        labels
            .iter()
            .any(|(t, p)| t.contains("1 / 1") && t.contains("A1") && p.x < 340.),
        "{labels:?}"
    );
    assert!(
        labels
            .iter()
            .any(|(t, p)| t == "Alpha" && p.x > 340. && p.y > 210.)
    );
    frame(&ctx, &mut app, 680., key(Key::Escape, Modifiers::NONE), &[]);
    frame(
        &ctx,
        &mut app,
        1190.,
        vec![Event::Paste("new value".into())],
        &[],
    );
    assert!(app.tabs[1].dirty && !app.tabs[0].dirty);
    let labels = frame(&ctx, &mut app, 1190., vec![], &[]);
    let pos = labels.iter().find(|(t, _)| t.ends_with("交换")).unwrap().1;
    click(&ctx, &mut app, 1190., pos + vec2(5., 5.));
    assert_eq!(app.active, 0);
    assert_eq!(app.reference, Some(app.tabs[1].id));
    app.close_tab(0);
    assert!(app.reference.is_none());
    assert_eq!(app.active, 0);
    assert!(app.tabs[0].dirty);
}

#[test]
fn find_keyboard_reveals_distant_matches_and_never_edits_cells() {
    let ctx = Context::default();
    let mut app = Office::new(&ctx, ColorImage::filled([24, 24], Color32::WHITE));
    let doc = Doc::Book(vec![
        sheet_with("汇总", &[((60, 899), "NKG测试"), ((1, 1050), "nkg测试")]),
        sheet_with("第二张", &[((0, 0), "Nkg测试")]),
    ]);
    app.add(Session::new(doc.clone(), None));
    frame(&ctx, &mut app, 890., vec![], &[]);
    frame(&ctx, &mut app, 890., key(Key::F, Modifiers::COMMAND), &[]);
    assert!(app.tabs[0].view.find.open);
    frame(
        &ctx,
        &mut app,
        890.,
        vec![Event::Paste("nkg测试".into())],
        &[],
    );
    let labels = frame(&ctx, &mut app, 890., vec![], &[]);
    assert_eq!(
        app.tabs[0].view.find.hits,
        [Hit(0, 899, 60), Hit(0, 1050, 1), Hit(1, 0, 0)]
    );
    assert_eq!(app.tabs[0].view.cell, (60, 899));
    assert!(
        labels.iter().any(|(t, p)| t == "NKG测试" && p.y > 240.),
        "{labels:?}"
    );
    for (modifiers, page, cell) in [
        (Modifiers::SHIFT, 1, (0, 0)),
        (Modifiers::NONE, 0, (60, 899)),
        (Modifiers::NONE, 0, (1, 1050)),
    ] {
        frame(&ctx, &mut app, 890., key(Key::Enter, modifiers), &[]);
        assert_eq!((app.tabs[0].view.page, app.tabs[0].view.cell), (page, cell));
    }
    frame(
        &ctx,
        &mut app,
        890.,
        key(Key::Backspace, Modifiers::NONE),
        &[],
    );
    frame(&ctx, &mut app, 890., key(Key::Escape, Modifiers::NONE), &[]);
    assert!(!app.tabs[0].view.find.open);
    assert!(!app.tabs[0].dirty && app.tabs[0].doc == doc);
    let labels = frame(&ctx, &mut app, 890., vec![], &[]);
    assert!(
        labels.iter().any(|(t, p)| t == "NKG测试" && p.y > 180.),
        "{labels:?}"
    );
    frame(&ctx, &mut app, 890., key(Key::F, Modifiers::COMMAND), &[]);
    frame(&ctx, &mut app, 890., vec![Event::Paste("nkg".into())], &[]);
    assert_eq!(app.tabs[0].view.find.query, "nkg");
    app.add(Session::new(Doc::new(0), None));
    frame(&ctx, &mut app, 890., vec![], &[]);
    assert!(app.tabs[1].view.find.query.is_empty());
    let labels = frame(
        &ctx,
        &mut app,
        890.,
        key(Key::Tab, Modifiers::COMMAND | Modifiers::SHIFT),
        &[],
    );
    assert_eq!(app.active, 0);
    assert_eq!(app.tabs[0].view.find.query, "nkg");
    assert!(
        labels.iter().any(|(t, p)| t == "NKG测试" && p.y > 240.),
        "{labels:?}"
    );
    frame(&ctx, &mut app, 890., key(Key::Escape, Modifiers::NONE), &[]);
    frame(&ctx, &mut app, 890., vec![Event::Paste("改动".into())], &[]);
    let Doc::Book(sheets) = &app.tabs[0].doc else {
        unreachable!()
    };
    assert_eq!(sheets[0].cells[&(60, 899)].raw, "改动");
    frame(&ctx, &mut app, 890., key(Key::F, Modifiers::COMMAND), &[]);
    assert_eq!(app.tabs[0].view.find.hits.len(), 2);
    app.tabs[0].undo(false);
    frame(&ctx, &mut app, 890., vec![], &[]);
    assert_eq!(app.tabs[0].view.find.hits.len(), 3);
}

#[test]
fn searches_values_formulas_text_objects_and_reordered_pdf_pages() -> Result<()> {
    use lopdf::{Document, dictionary};
    let mut sheet = sheet_with("分析", &[((0, 0), "0.25"), ((1, 0), "=A1*8")]);
    Arc::make_mut(&mut sheet.cells)
        .get_mut(&(0, 0))
        .unwrap()
        .format = table_io::NumberFormat::Percent;
    let mut book = Session::new(Doc::Book(vec![sheet]), None);
    for (query, col) in [("25.00%", 0), ("a1*", 1), ("2", 0)] {
        book.view.find.query = query.into();
        book.view.find.refresh(&book.doc);
        assert_eq!(book.view.find.hits[0], Hit(0, 0, col));
    }
    assert_eq!(book.view.find.hits.len(), 2);
    let mut pdf = Document::load_mem(&Doc::new(2).encode()?)?;
    let id = pdf.get_pages()[&1];
    let font=pdf.add_object(dictionary!{"Type"=>"Font", "Subtype"=>"Type1", "BaseFont"=>"Helvetica", "Encoding"=>"WinAnsiEncoding"});
    pdf.get_dictionary_mut(id)?
        .set("Resources", dictionary! {"Font"=>dictionary!{"F1"=>font}});
    pdf.add_page_contents(id, b"BT /F1 12 Tf 10 10 Td (NEEDLE) Tj ET".to_vec())?;
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes)?;
    let page = pdf::open(bytes)?.remove(0);
    let mut slides = slides::Slide::default();
    slides.items[1].body = "Needle".into();
    for (doc, query, hit) in [
        (
            Doc::Word(vec![
                word::Block::default(),
                word::Block {
                    body: "标题".into(),
                    ..Default::default()
                },
            ]),
            "标题",
            Hit(1, 0, 0),
        ),
        (Doc::Slides(vec![slides]), "needle", Hit(0, 1, 0)),
        (
            Doc::Pdf(vec![pdf::Page::blank(), page]),
            "needle",
            Hit(1, 0, 0),
        ),
    ] {
        let mut s = Session::new(doc, None);
        s.view.find.query = query.into();
        s.view.find.refresh(&s.doc);
        assert_eq!(s.view.find.hits, [hit]);
        s.jump(0);
        assert_eq!(s.view.page, hit.0);
        assert_eq!(s.view.object, hit.1);
    }
    Ok(())
}
