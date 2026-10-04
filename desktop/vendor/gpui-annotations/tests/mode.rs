//! Drives annotation mode through GPUI's real inspector: toggle it, click an
//! element, type a note, press Enter, and read the inbox the way an agent
//! would. No `use gpui_kit::*`: with `test-support` on, that glob would
//! shadow the built-in `#[test]` the `#[gpui_kit::test]` expansion uses.

use std::collections::BTreeMap;

use gpui_annotations::store::Store;
use gpui_annotations::{AnnotateExt as _, AnnotationConfig, Status};
use gpui_kit::test::{TestSupportExt as _, TestWindowExt as _};
use gpui_kit::{
    AppContext as _, Bounds, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    Point, Render, Styled as _, TestAppContext, Window, WindowBounds, WindowOptions, div, px, size,
};

struct Demo;

impl Render for Demo {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .child(
                div()
                    .p_4()
                    .child(
                        div()
                            .id("save-button")
                            .test_support()
                            .w(px(120.))
                            .h(px(32.))
                            .child("Save"),
                    )
                    .annotation_scope("Demo/Footer"),
            )
            .annotation_scope("Demo")
    }
}

#[gpui_kit::test]
fn clicking_an_element_and_pressing_enter_files_an_open_note_naming_it(cx: &mut TestAppContext) {
    let inbox = tempfile::tempdir().unwrap();
    let store = Store::new(inbox.path());
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        gpui_annotations::init(
            AnnotationConfig::new("Demo", env!("CARGO_MANIFEST_DIR")).store(store.clone()),
            cx,
        )
    });
    let (handle, _) = cx
        .update(|cx| {
            let bounds = Bounds {
                origin: Point::default(),
                size: size(px(1000.), px(600.)),
            };
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    ..Default::default()
                },
                cx,
                |_, cx| cx.new(|_| Demo),
            )
        })
        .unwrap();

    cx.update_window(handle, |_, window, cx| {
        gpui_annotations::set_context_provider(window, cx, |_, _| {
            BTreeMap::from([("screen".to_string(), "demo".to_string())])
        });
        gpui_annotations::toggle(window, cx);
        window.render_frame(cx);
        // Picking: the click selects the element instead of reaching it.
        window.click("save-button", cx);
    })
    .unwrap();
    cx.run_until_parked();

    cx.update_window(handle, |_, window, cx| {
        window.input("Make it green", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();

    let listing = store.list().unwrap();
    let [note] = listing.annotations.as_slice() else {
        panic!("expected one note, got {:#?}", listing);
    };
    assert_eq!(note.status, Status::Open);
    assert_eq!(note.comment, "Make it green");
    assert_eq!(note.app, "Demo");
    assert_eq!(note.context.get("screen").map(String::as_str), Some("demo"));
    assert_eq!(note.target.scope_chain(), "Demo › Demo/Footer");
    let source = note
        .target
        .source
        .as_ref()
        .expect("picked element's source");
    assert!(source.in_project, "{source}");
    assert!(source.file.ends_with("tests/mode.rs"), "{source}");
    assert_eq!(note.target.reference, Some(source.to_string()));
    assert_eq!(
        note.target.element_path.last().map(String::as_str),
        Some("save-button")
    );

    // After saving, the next click picks again rather than reaching the app.
    cx.update_window(handle, |_, window, cx| {
        assert!(window.is_inspector_picking(cx))
    })
    .unwrap();
}
