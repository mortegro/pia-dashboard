//! The ⌘, Einstellungen dialog: importing a Vergütungstabelle by dropping it onto the dialog, switching versions
//! on and off, the persisted activation, and the fallback to the latest active version.

mod common;

use common::{boot, load_sample, open_workspace, pin_config_dir};
use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, ExternalPaths, FileDropEvent, InputEvent as _, TestAppContext,
};
use pia_dashboard::model::dates::fmt_euro;
use pia_dashboard::settings::AppSettings;

const FIRST: &str = "PIA-Leistungen-Preise-20260101-20260630.csv";
const MARCH: &str = "PIA-Leistungen-Preise-20260301-20260331.csv";
const HEADER: &str = "Bereich;Kategorie;Entgeltschluessel;Geb.Nr.;Minuten;Verguetung_EUR;Leistungsbeschreibung";

/// Moves the pointer onto the dialog, then drops `path` there. The pointer move matters: the dialog was opened
/// with ⌘, and GPUI reports no hover while the last input was a key press (file-drop events do not reset that).
fn drop_on_dialog(cx: &mut TestAppContext, handle: AnyWindowHandle, path: std::path::PathBuf) {
    cx.update_window(handle, |_, window, cx| {
        window.hover("settings-dialog", cx);
        let position = window.find("settings-dialog").bounds().center();
        let paths = ExternalPaths([path].into_iter().collect());
        window.dispatch_event(FileDropEvent::Entered { position, paths }.to_platform_input(), cx);
        window.dispatch_event(FileDropEvent::Submit { position }.to_platform_input(), cx);
    })
    .unwrap();
    cx.run_until_parked();
}

fn click(cx: &mut TestAppContext, handle: AnyWindowHandle, id: &str) {
    cx.update_window(handle, |_, window, cx| window.click(id.to_string(), cx))
        .unwrap();
    cx.run_until_parked();
}

#[gpui_kit::test]
fn importing_and_toggling_tariff_versions_reprices_and_persists(cx: &mut TestAppContext) {
    boot(cx);
    let (handle, workspace, temp) = open_workspace(cx);
    load_sample(cx, handle, &workspace);
    let _env = pin_config_dir(&temp);

    cx.update_window(handle, |_, window, cx| window.press("cmd-,", cx)).unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            window.find(format!("tarif-row-{FIRST}")).label(),
            Some("01.01.2026–30.06.2026 · aktiv")
        );
        assert_eq!(window.find(format!("tarif-active-{FIRST}")).checked(), Some(true));
    })
    .unwrap();

    // A misnamed table is rejected and nothing is added.
    let misnamed = temp.path().join("preise.csv");
    std::fs::write(&misnamed, format!("{HEADER}\nEP;Kat;2;0114;45;10,00;X\n")).unwrap();
    drop_on_dialog(cx, handle, misnamed);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.notifications(cx).len(), 1, "one error notification");
        assert!(window.try_find("tarif-row-preise.csv").is_none());
        // The drop went to the dialog, not to the workbook loader underneath.
        assert_eq!(window.find("file-status").label(), Some("test.xls · 6 Leistungen"));
    })
    .unwrap();

    // March table: P0114 at 10 €; it starts later than the embedded table, so it wins for the March week
    // (2 + 1 + 3 = 6 × P0114).
    let march = temp.path().join(MARCH);
    std::fs::write(&march, format!("{HEADER}\nEP;Kat;2;0114;45;10,00;X\n")).unwrap();
    drop_on_dialog(cx, handle, march);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(format!("tarif-active-{MARCH}")).checked(), Some(true));
        assert_eq!(window.find("stat-amount").label(), Some(fmt_euro(60.0).as_str()));
    })
    .unwrap();
    assert!(temp.path().join("tarife").join(MARCH).is_file(), "copied into the default tariff folder");

    // Deactivating the March table and the embedded January–June table leaves March uncovered: the latest active
    // version (01.07.2026–31.12.2028) prices it as fallback.
    click(cx, handle, &format!("tarif-active-{MARCH}"));
    click(cx, handle, &format!("tarif-active-{FIRST}"));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find(format!("tarif-active-{MARCH}")).checked(), Some(false));
        assert_eq!(
            window.find(format!("tarif-row-{FIRST}")).label(),
            Some("01.01.2026–30.06.2026 · inaktiv")
        );
        assert!(window.try_find("tarif-period-error").is_none());
    })
    .unwrap();
    let mut disabled = AppSettings::load().disabled_tarife;
    disabled.sort();
    assert_eq!(disabled, [FIRST, MARCH]);

    cx.update_window(handle, |_, window, cx| {
        window.close_dialog(cx);
        window.render_frame(cx);
        let fallback = window.find("tarif-fallback-info");
        let text = fallback.label().unwrap();
        assert!(text.contains("01.07.2026–31.12.2028"), "{text}");
        assert!(text.contains("10.02.2026"), "{text}");
    })
    .unwrap();
}
