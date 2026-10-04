//! ⌘⇧A opens annotation mode on the real `Workspace`; picking the headline sum and saving a note files it with the
//! Overview scope, the sum's element id, and what the window showed.

mod common;

use common::{boot, load_sample, open_workspace};
use gpui_annotations::{AnnotationConfig, Status, store::Store};
use gpui_kit::{AppContext as _, TestAppContext};
use gpui_kit::test::TestWindowExt;

#[gpui_kit::test]
fn cmd_shift_a_files_a_note_on_the_headline_sum(cx: &mut TestAppContext) {
    let inbox = tempfile::tempdir().unwrap();
    let store = Store::new(inbox.path());
    boot(cx);
    cx.update(|cx| {
        gpui_annotations::init(
            AnnotationConfig::new("PIA", env!("CARGO_MANIFEST_DIR")).store(store.clone()),
            cx,
        )
    });
    let (handle, workspace, _temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);

    cx.update_window(handle, |_, window, cx| {
        // The toggle targets the active window, as on the desktop.
        window.activate_window();
        window.press("cmd-shift-a", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert!(window.is_inspector_picking(cx), "⌘⇧A did not open annotation mode");
        window.render_frame(cx);
        window.click("stat-amount", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        window.input("Summe prüfen", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let listing = store.list().unwrap();
    let [note] = listing.annotations.as_slice() else {
        panic!("expected one note, got {listing:#?}");
    };
    assert_eq!(note.status, Status::Open);
    assert_eq!(note.comment, "Summe prüfen");
    assert_eq!(
        note.target.element_path.last().map(String::as_str),
        Some("stat-amount")
    );
    assert!(
        note.target.scope_chain().ends_with("Workspace/Overview"),
        "scope chain: {}",
        note.target.scope_chain()
    );
    let context = |key: &str| note.context.get(key).map(String::as_str);
    assert_eq!(context("view"), Some("Übersicht"));
    assert_eq!(context("period"), Some("März 2026"));
    assert_eq!(context("selected"), Some("2/2"));
    assert!(
        context("file").is_some_and(|file| file.contains("test.xls")),
        "file context: {:?}",
        context("file")
    );
}
