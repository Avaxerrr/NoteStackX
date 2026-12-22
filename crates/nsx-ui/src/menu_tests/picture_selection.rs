use super::*;
use crate::rich::Action;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use iced::keyboard::{
    Key, Modifiers,
    key::{Code, Named, Physical},
};
use image::ImageEncoder;
use nsx_application::rich::{Alignment, Rich};

const COLORS: [[u8; 4]; 3] = [[220, 45, 60, 255], [16, 190, 72, 255], [18, 87, 251, 255]];

fn setup(text: &str, alignment: Alignment) -> App {
    let mut app = boot(None, false);
    let mut rich = Rich {
        alignment,
        ..Default::default()
    };
    let mut pictures = Vec::new();
    for (i, color) in COLORS.iter().enumerate() {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                &color.repeat(96 * 210),
                96,
                210,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        pictures.push((
            String::new(),
            crate::rich::pictures::thumbnail(&bytes).unwrap(),
        ));
        rich.images.push(STANDARD.encode(bytes).into());
        rich.positions.insert(i, 0);
    }
    app.add(Snapshot {
        rich: Some(rich.into()),
        text: text.into(),
        ..Snapshot::default()
    });
    app.tab_mut().pictures = pictures;
    app
}

#[test]
fn gallery_close_stays_above_the_track_after_scrolling() {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut app = setup("", Alignment::Left);
        app.tab_mut().media.gallery = true;
        let mut w = Window::new(&app);
        let frame = w.paint_scaled(&app, SIZE, scale);
        w.pointer(
            &mut app,
            Point::new(960., 365.),
            Mouse::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Lines { x: 0., y: -8. },
            },
        );
        let after = w.paint_scaled(&app, SIZE, scale);
        assert!(after.data() != frame.data());
        click(&mut w, &mut app, SIZE.width - 17., 153.);
        assert!(!app.tab().media.gallery);
        assert_eq!(app.tab().pictures.len(), 3);
    }
}

fn center(frame: &tiny_skia::Pixmap, index: usize, scale: f32) -> Point {
    let w = frame.width() as usize;
    let pixels = frame.data().as_chunks::<4>().0;
    let first = pixels
        .iter()
        .position(|c| *c == COLORS[index])
        .expect("picture visible");
    let last = pixels.iter().rposition(|c| *c == COLORS[index]).unwrap();
    Point::new(
        (first % w + last % w) as f32 / (2. * scale),
        (first / w + last / w) as f32 / (2. * scale),
    )
}

fn key(name: Named, code: Code) -> Event {
    Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: Key::Named(name),
        modified_key: Key::Named(name),
        physical_key: Physical::Code(code),
        modifiers: Modifiers::empty(),
        location: iced::keyboard::Location::Standard,
        text: None,
        repeat: false,
    })
}

#[test]
fn picture_only_note_select_middle_and_remove_from_toolbar_then_undo() {
    for scale in [1., 1.25, 1.5] {
        let mut app = setup("", Alignment::Left);
        app.prefs.dark = true;
        let original = app.tab().rich.clone().unwrap();
        let mut w = Window::new(&app);
        let frame = w.paint_scaled(&app, SIZE, scale);
        let p = center(&frame, 1, scale);
        click(&mut w, &mut app, p.x, p.y);
        assert_eq!(app.tab().media.selected, Some(1));
        assert!(!app.tab().history.dirty());
        let selected = w.paint_scaled(&app, SIZE, scale);
        assert_ne!(frame.data(), selected.data());
        click(&mut w, &mut app, 1004., 104.);
        assert!(app.tab().media.selected.is_none());
        let rich = app.tab().rich.as_ref().unwrap();
        assert_eq!(
            rich.images,
            [original.images[0].clone(), original.images[2].clone()]
        );
        assert_eq!(rich.positions.len(), 2);
        assert!(app.tab().history.dirty());
        assert!(app.tab().source().is_empty());
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let decoded = workloads::completion(&rt, app.update(Msg::Undo(false)));
        send(&mut app, decoded);
        assert_eq!(app.tab().rich.as_ref(), Some(&original));
        center(&w.paint(&app), 1, 1.);
        send(&mut app, Msg::Undo(true));
        assert_eq!(app.tab().rich.as_ref().unwrap().images.len(), 2);
    }
}

#[test]
fn picture_keys_do_not_delete_neighboring_text_and_escape_cancels() {
    for (name, code) in [
        (Named::Delete, Code::Delete),
        (Named::Backspace, Code::Backspace),
    ] {
        let mut app = setup("Before\nAfter", Alignment::Center);
        let mut w = Window::new(&app);
        w.paint(&app);
        click(&mut w, &mut app, 542., 154.);
        let p = center(&w.paint(&app), 0, 1.);
        click(&mut w, &mut app, p.x, p.y);
        assert_eq!(app.tab().media.selected, Some(0));
        send(
            &mut app,
            Msg::Key(Key::Named(Named::Escape), Modifiers::empty()),
        );
        assert_eq!(app.tab().media.selected, None);
        assert_eq!(app.tab().rich.as_ref().unwrap().images.len(), 3);
        click(&mut w, &mut app, p.x, p.y);
        w.event(&mut app, p, key(name, code));
        assert_eq!(app.tab().rich.as_ref().unwrap().images.len(), 2);
        assert_eq!(app.tab().source(), "Before\nAfter");
    }
}

#[test]
fn picture_context_menu_targets_scrolled_aligned_image_and_ignores_stale_clicks() {
    let mut app = setup("Above\nBelow\nLast", Alignment::Right);
    let mut w = Window::new(&app);
    w.paint(&app);
    send(&mut app, Msg::Edit(ed::Action::Scroll { lines: 6 }));
    let p = center(&w.paint(&app), 1, 1.);
    let original = app.tab().rich.clone().unwrap();
    w.pointer(&mut app, p, Mouse::ButtonPressed(Button::Right));
    assert_eq!(app.menu, Some(Menu::Context));
    assert_eq!(app.tab().media.selected, Some(1));
    let pos = app.menus.position(SIZE.width, SIZE.height, 106.);
    w.paint(&app);
    click(&mut w, &mut app, pos.x + 68., pos.y + 21.);
    assert_eq!(
        app.tab().rich.as_ref().unwrap().images,
        [original.images[0].clone(), original.images[2].clone()]
    );
    send(
        &mut app,
        Msg::Rich(Action::SelectPicture {
            tab: 999,
            revision: 0,
            index: 0,
            menu: None,
        }),
    );
    assert!(app.tab().media.selected.is_none());
    assert_eq!(app.tab().source(), "Above\nBelow\nLast");
}
