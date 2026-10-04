//! The ⌘, Einstellungen dialog: every Vergütungstabelle version (embedded and imported) with a switch to
//! activate or deactivate it, plus importing new tables (file picker or drop onto the dialog) into the tariff
//! folder. Each change persists at once through [`Settings::update`] and reloads the dashboard's
//! `tarif_periods`, so prices update while the dialog is still open. There is no save button.

use std::path::PathBuf;

use gpui_annotations::AnnotateExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, WindowExt as _,
    button::Button,
    h_flex,
    notification::Notification,
    switch::Switch,
    tag::Tag,
    v_flex,
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, ExternalPaths, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, TestSupportExt as _, Window, div, prelude::FluentBuilder as _, px,
};

use crate::model::dashboard::Dashboard;
use crate::model::tarif::{TarifSource, fallback_period, import_tarif_file, load_tarif_periods};
use crate::settings::Settings;

pub struct SettingsDialog {
    dashboard: Entity<Dashboard>,
    /// Resolved once by `Workspace::new`: env vars are process-global, so re-reading them later could pick up
    /// another value than the one the tables were loaded from.
    tarif_dir: PathBuf,
    _subscriptions: Vec<Subscription>,
}

impl SettingsDialog {
    pub fn open(dashboard: Entity<Dashboard>, tarif_dir: PathBuf, window: &mut Window, cx: &mut App) {
        let view = cx.new(|cx| Self {
            _subscriptions: vec![cx.observe(&dashboard, |_, _, cx| cx.notify())],
            dashboard,
            tarif_dir,
        });
        window.open_dialog(cx, move |dialog, _, _| {
            dialog.title("Einstellungen").w(px(640.)).child(view.clone())
        });
    }

    /// Re-reads all versions with the persisted activation and hands them to the dashboard.
    fn reload(&self, cx: &mut Context<Self>) {
        let disabled = Settings::get(cx).read(cx).disabled_tarife.clone();
        let periods = load_tarif_periods(Some(&self.tarif_dir), &disabled);
        self.dashboard.update(cx, |dashboard, cx| {
            dashboard.tarif_periods = periods;
            cx.notify();
        });
    }

    fn set_active(&mut self, file_name: &str, active: bool, cx: &mut Context<Self>) {
        tracing::info!(file = file_name, active, "toggling tariff version");
        Settings::update(cx, |settings, _| settings.set_tarif_active(file_name, active));
        self.reload(cx);
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = rfd::FileDialog::new()
            .add_filter("Vergütungstabelle (CSV)", &["csv"])
            .pick_files();
        if let Some(paths) = picked {
            self.import(&paths, window, cx);
        }
    }

    /// Copies each valid table into the tariff folder and activates it; rejected files are reported together.
    fn import(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let mut imported = Vec::new();
        let mut errors = Vec::new();
        for path in paths {
            match import_tarif_file(path, &self.tarif_dir) {
                Ok(name) => imported.push(name),
                Err(err) => {
                    tracing::warn!(path = %path.display(), error = %err, "tariff import failed");
                    errors.push(err.to_string());
                }
            }
        }
        if !imported.is_empty() {
            tracing::info!(files = ?imported, dir = %self.tarif_dir.display(), "imported tariff tables");
            // A re-imported table that had been deactivated is meant to be used.
            Settings::update(cx, |settings, _| {
                for name in &imported {
                    settings.set_tarif_active(name, true);
                }
            });
            self.reload(cx);
            window.push_notification(
                Notification::success(format!("{} Vergütungstabelle(n) importiert", imported.len())),
                cx,
            );
        }
        if !errors.is_empty() {
            window.push_notification(
                Notification::error(format!("Import fehlgeschlagen:\n{}", errors.join("\n"))),
                cx,
            );
        }
    }
}

impl Render for SettingsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let border = theme.border;
        let periods = &self.dashboard.read(cx).tarif_periods;
        let fallback = fallback_period(periods).map(|p| p.file_name.clone());

        let rows = periods.iter().map(|period| {
            let name = period.file_name.clone();
            let source = match period.source {
                TarifSource::Embedded => "mitgeliefert",
                TarifSource::Imported => "importiert",
            };
            let is_fallback = fallback.as_deref() == Some(name.as_str());
            h_flex()
                .id(SharedString::from(format!("tarif-row-{name}")))
                .test_support()
                .aria_label(format!("{} · {}", period.label, if period.active { "aktiv" } else { "inaktiv" }))
                .gap_3()
                .px_3()
                .py_2()
                .items_center()
                .border_b_1()
                .border_color(border)
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_sm().child(period.label.clone()))
                        .child(div().text_xs().text_color(muted).truncate().child(format!(
                            "{name} · {source} · {} Leistungen",
                            period.map.len()
                        ))),
                )
                .when(is_fallback, |row| {
                    row.child(Tag::info().small().child("Fallback"))
                })
                .child(
                    Switch::new(SharedString::from(format!("tarif-active-{name}")))
                        .checked(period.active)
                        .accessibility_label(format!("{} verwenden", period.label))
                        .tooltip(if period.active { "Aktiv: wird verwendet" } else { "Inaktiv: wird ignoriert" })
                        .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                            this.set_active(&name, *checked, cx);
                        })),
                )
        });

        v_flex()
            .id("settings-dialog")
            .test_support()
            .gap_3()
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.import(paths.paths(), window, cx);
            }))
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(div().flex_1().text_base().child("Vergütungstabellen"))
                    .child(
                        Button::new("import-tarif")
                            .small()
                            .outline()
                            .icon(IconName::FileUp)
                            .label("Tabelle importieren …")
                            .on_click(cx.listener(|this, _, window, cx| this.pick_files(window, cx))),
                    ),
            )
            .child(div().text_xs().text_color(muted).child(
                "Aktive Tabellen bestimmen die Vergütung je Leistungsdatum. Deckt keine aktive Tabelle ein Datum ab, \
                 gilt die zuletzt beginnende aktive Tabelle (Fallback).",
            ))
            .child(
                v_flex()
                    .id("tarif-list")
                    .max_h(px(360.))
                    .overflow_y_scroll()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .children(rows),
            )
            .child(div().text_xs().text_color(muted).child(format!(
                "Import: PIA-Leistungen-Preise-JJJJMMTT-JJJJMMTT.csv auswählen oder hierher ziehen. Ordner: {}",
                self.tarif_dir.display()
            )))
            .annotation_scope("SettingsDialog")
    }
}
