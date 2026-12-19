use super::drawer_tests::{click, drawer, drawer_has_keys, key, plan, row};
use super::frame::Frame;
use super::paste_tests::CUT;
use super::tests::{app, frame, real};
use gpui::{Keystroke, Modifiers, VisualTestContext};
use std::path::Path;
use testkit::under;
use ui_kit::Controls;

fn text(cx: &mut VisualTestContext) -> String {
    frame(cx).read_with(cx, |f: &Frame, cx| {
        f.shell().unwrap().read(cx).page.read(cx).text().to_owned()
    })
}

fn cut(cx: &mut VisualTestContext, path: &Path) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let name = format!("cut-{}", runtime::encode_path(path));
    cx.update(|_, cx| cx.global::<Controls>().shown.contains(name.as_str()))
}

#[test]
fn a_character_typed_on_a_drawer_row_goes_into_its_note_unless_a_command_key_is_held() {
    let altgr = |m: Modifiers| Modifiers {
        control: true,
        alt: true,
        ..m
    };
    for (held, modifiers, typed) in [
        ("nothing", Modifiers::none(), true),
        ("shift", Modifiers::shift(), true),
        ("ctrl", Modifiers::control(), false),
        ("alt", Modifiers::alt(), false),
        ("ctrl+alt", altgr(Modifiers::none()), true),
        ("ctrl+alt+shift", altgr(Modifiers::shift()), true),
        ("cmd", Modifiers::command(), false),
        ("ctrl+alt+cmd", altgr(Modifiers::command()), false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let mut app = app();
        let (_, work, cx) = plan(&mut app, &real(&dir));
        cx.simulate_keystrokes(key());
        let release = runtime::canonicalize(&under(&work, "release.org")).unwrap();
        click(cx, &row(&release));
        assert_eq!(drawer(cx), (true, true), "{held}: docked");
        assert!(drawer_has_keys(cx), "{held}: the row keeps the keys");
        let euro = Keystroke {
            modifiers,
            key: "e".into(),
            key_char: Some("€".into()),
        };
        cx.update(|window, cx| window.dispatch_keystroke(euro, cx));
        cx.run_until_parked();
        let note = text(cx);
        let times = note.matches('€').count();
        assert_eq!(times, usize::from(typed), "{held}: {note:?}");
        if !typed {
            cx.simulate_keystrokes(CUT);
            assert!(cut(cx, &release), "{held}: and Ctrl+X still cuts the row");
        }
    }
}
