//! Window root: title bar, header (title + file-info button, the Zeitraum
//! switcher in the middle, file/filter/settings icon buttons), the empty state
//! until a workbook is loaded, then the tab bar with the active view plus the
//! Mitarbeiter column. Owns the
//! focus handle so the "Workspace" key context is active from the first frame,
//! the shared `Entity<Dashboard>`, the file-loading entry points (⌘O, button,
//! drag & drop) and the tariff folder the settings dialog imports into.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui_annotations::AnnotateExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Selectable as _, Sizable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    notification::Notification,
    tab::{Tab, TabBar},
    v_flex,
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, ExternalPaths, FocusHandle,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use super::detail_panel::DetailPanel;
use super::settings_dialog::SettingsDialog;
use super::{View, chart_panel, filter_panel, overview, period_switcher};
use crate::actions::{
    ExportCsv, NextPeriod, OpenFile, OpenSettings, PrevPeriod, ShowChart, ShowDetail,
    ShowOverview, ToggleFilters,
};
use crate::model::dashboard::Dashboard;
use crate::model::import::{Entry, read_entries};
use crate::model::tarif::load_tarif_periods;
use crate::settings::Settings;

const LOAD_LABEL: &str = "Datei laden (.xls / .xlsx)";

pub struct Workspace {
    dashboard: Entity<Dashboard>,
    view: View,
    /// Closed until the first load (the web app opens the drawer then).
    filters_open: bool,
    /// `""`, `"Lade …"` or `"{file name} · {n} Leistungen"`.
    file_status: SharedString,
    detail: Entity<DetailPanel>,
    /// Resolved once at startup (env var > settings file > default): tables are read from and imported into it.
    tarif_dir: PathBuf,
    focus_handle: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (tarif_dir, disabled) = {
            let settings = Settings::get(cx).read(cx);
            (settings.resolved_tarif_dir(), settings.disabled_tarife.clone())
        };
        let dashboard = cx.new(|_| Dashboard::new(load_tarif_periods(Some(&tarif_dir), &disabled)));
        let detail = cx.new(|cx| DetailPanel::new(dashboard.clone(), window, cx));

        // Every mutation goes through `dashboard.update(.. cx.notify())`; the
        // workspace re-renders the active tab body from it.
        let subscriptions = vec![cx.observe(&dashboard, |_, _, cx| cx.notify())];

        let focus_handle = cx.focus_handle();
        // Focus up front so the "Workspace" key bindings work from frame one.
        focus_handle.focus(window, cx);

        // Each note made in annotation mode records what the window showed.
        let workspace = cx.entity().downgrade();
        gpui_annotations::set_context_provider(window, cx, move |_, cx| {
            workspace
                .upgrade()
                .map(|workspace| workspace.read(cx).annotation_context(cx))
                .unwrap_or_default()
        });

        Self {
            dashboard,
            view: View::default(),
            filters_open: false,
            file_status: SharedString::default(),
            detail,
            tarif_dir,
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    pub fn dashboard(&self) -> &Entity<Dashboard> {
        &self.dashboard
    }

    /// Replaces the dashboard data and opens the filter column. Public so tests
    /// can load a synthetic fixture without a file dialog.
    pub fn load_entries(
        &mut self,
        entries: Vec<Entry>,
        file_name: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = entries.len();
        tracing::debug!(entries = count, file = file_name, "loading entries");
        self.dashboard.update(cx, |dashboard, cx| {
            dashboard.load_entries(entries);
            cx.notify();
        });
        self.file_status = format!("{file_name} · {count} Leistungen").into();
        self.filters_open = true;
        cx.notify();
    }

    /// Reads the workbook at `path`; on failure the previous data stays and the
    /// error is shown as a notification.
    fn load_path(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.file_status = "Lade …".into();
        match read_entries(path) {
            Ok(entries) => {
                let name = path
                    .file_name()
                    .map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
                self.load_entries(entries, &name, window, cx);
            }
            Err(err) => {
                tracing::warn!(path = %path.display(), error = %err, "failed to read workbook");
                // The web app clears the status on failure, while the
                // previously loaded data (if any) keeps showing.
                self.file_status = SharedString::default();
                window.push_notification(
                    Notification::error(format!("Fehler beim Einlesen der Datei:\n{err}")),
                    cx,
                );
                cx.notify();
            }
        }
    }

    fn open_file(&mut self, _: &OpenFile, window: &mut Window, cx: &mut Context<Self>) {
        let picked = rfd::FileDialog::new()
            .add_filter("Excel", &["xls", "xlsx", "xlsm", "xlsb", "ods"])
            .pick_file();
        if let Some(path) = picked {
            self.load_path(&path, window, cx);
        }
    }

    fn open_settings(&mut self, _: &OpenSettings, window: &mut Window, cx: &mut Context<Self>) {
        SettingsDialog::open(self.dashboard.clone(), self.tarif_dir.clone(), window, cx);
    }

    fn toggle_filters(&mut self, _: &ToggleFilters, _: &mut Window, cx: &mut Context<Self>) {
        if self.dashboard.read(cx).is_loaded() {
            self.filters_open = !self.filters_open;
            cx.notify();
        }
    }

    /// Used by the filter column's close button.
    pub(super) fn set_filters_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.filters_open = open;
        cx.notify();
    }

    fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn prev_period(&mut self, _: &PrevPeriod, _: &mut Window, cx: &mut Context<Self>) {
        self.dashboard.update(cx, |dashboard, cx| {
            if dashboard.prev_period() {
                cx.notify();
            }
        });
    }

    fn next_period(&mut self, _: &NextPeriod, _: &mut Window, cx: &mut Context<Self>) {
        self.dashboard.update(cx, |dashboard, cx| {
            if dashboard.next_period() {
                cx.notify();
            }
        });
    }

    fn export_csv(&mut self, _: &ExportCsv, window: &mut Window, cx: &mut Context<Self>) {
        if self.dashboard.read(cx).is_loaded() {
            self.detail
                .update(cx, |detail, cx| detail.export_csv(window, cx));
        }
    }

    /// What the window shows, in words an agent can match against the UI.
    fn annotation_context(&self, cx: &App) -> BTreeMap<String, String> {
        let dashboard = self.dashboard.read(cx);
        let view = match self.view {
            View::Overview => "Übersicht",
            View::Detail => "Detailtabelle",
            View::Chart => "Verlauf",
        };
        BTreeMap::from([
            ("view".to_string(), view.to_string()),
            (
                "period".to_string(),
                dashboard
                    .current_period()
                    .map_or_else(|| "–".to_string(), |p| p.label.clone()),
            ),
            (
                "selected".to_string(),
                format!("{}/{}", dashboard.selected.len(), dashboard.employees.len()),
            ),
            ("file".to_string(), self.file_status.to_string()),
        ])
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let loaded = self.dashboard.read(cx).is_loaded();
        let muted = cx.theme().muted_foreground;

        let header = h_flex()
            .id("header")
            .flex_shrink_0()
            .px_4()
            .py_2()
            .gap_3()
            .items_center()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .id("app-title")
                            .test_support()
                            .text_lg()
                            .child("Leistungen je Mitarbeiter"),
                    )
                    .child(
                        // The loaded file name only shows as the info button's tooltip.
                        div()
                            .id("file-status")
                            .test_support()
                            .aria_label(self.file_status.clone())
                            .when(!self.file_status.is_empty(), |status| {
                                status.child(
                                    Button::new("file-info")
                                        .ghost()
                                        .xsmall()
                                        .icon(IconName::Info)
                                        .tooltip(self.file_status.clone()),
                                )
                            }),
                    ),
            )
            .when(loaded, |header| {
                header.child(period_switcher::render(&self.dashboard, cx))
            })
            .child(
                h_flex()
                    .flex_1()
                    .justify_end()
                    .gap_1()
                    .items_center()
                    .child(
                        Button::new("open-file")
                            .small()
                            .ghost()
                            .icon(IconName::FolderOpen)
                            .tooltip(if loaded {
                                "Andere Datei laden (⌘O)"
                            } else {
                                "Datei laden (⌘O)"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_file(&OpenFile, window, cx)
                            })),
                    )
                    .when(loaded, |buttons| {
                        buttons.child(
                            Button::new("toggle-filters")
                                .small()
                                .ghost()
                                .selected(self.filters_open)
                                .icon(IconName::PanelRight)
                                .tooltip("Mitarbeiter (⌘⇧F)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.filters_open = !this.filters_open;
                                    cx.notify();
                                })),
                        )
                    })
                    .child(
                        Button::new("open-settings")
                            .small()
                            .ghost()
                            .icon(IconName::Settings)
                            .tooltip("Einstellungen (⌘,)")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open_settings(&OpenSettings, window, cx)
                            })),
                    ),
            );

        let body: AnyElement = if loaded {
            let view_body: AnyElement = match self.view {
                View::Overview => overview::render(self.dashboard.read(cx), cx).into_any_element(),
                View::Detail => self.detail.clone().into_any_element(),
                View::Chart => chart_panel::render(self.dashboard.read(cx), cx).into_any_element(),
            };
            let tabs = TabBar::new("view-tabs")
                .underline()
                .selected_index(self.view as usize)
                .on_click(cx.listener(|this, ix: &usize, _, cx| {
                    let view = match *ix {
                        0 => View::Overview,
                        1 => View::Detail,
                        _ => View::Chart,
                    };
                    this.set_view(view, cx);
                }))
                .children([
                    Tab::new().label("Übersicht"),
                    Tab::new().label("Detailtabelle (Prüfung)"),
                    Tab::new().label("Verlauf"),
                ]);
            let filters = self
                .filters_open
                .then(|| filter_panel::render(&self.dashboard, cx));
            h_flex()
                .flex_1()
                .min_h_0()
                .items_stretch()
                .overflow_hidden()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .min_h_0()
                        .h_full()
                        .items_stretch()
                        .overflow_hidden()
                        .child(div().flex_shrink_0().px_4().pt_2().child(tabs))
                        .child(
                            div()
                                .id("view-body")
                                .flex_1()
                                .min_h_0()
                                .min_w_0()
                                .overflow_x_hidden()
                                .overflow_y_scroll()
                                .p_4()
                                .child(view_body),
                        ),
                )
                .children(filters)
                .into_any_element()
        } else {
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_3()
                .p_6()
                .child(
                    Button::new("open-file-empty")
                        .primary()
                        .large()
                        .label(LOAD_LABEL)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_file(&OpenFile, window, cx)
                        })),
                )
                .child(
                    div()
                        .id("empty-state")
                        .test_support()
                        .max_w(px(360.))
                        .text_sm()
                        .text_center()
                        .text_color(muted)
                        .child(
                            "Lade eine konsolidierte Leistungen-Tabelle, um das Dashboard zu befüllen.",
                        ),
                )
                .into_any_element()
        };

        v_flex()
            .id("workspace")
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(Self::open_settings))
            .on_action(cx.listener(Self::toggle_filters))
            .on_action(cx.listener(Self::export_csv))
            .on_action(cx.listener(Self::prev_period))
            .on_action(cx.listener(Self::next_period))
            .on_action(cx.listener(|this, _: &ShowOverview, _, cx| {
                this.set_view(View::Overview, cx)
            }))
            .on_action(cx.listener(|this, _: &ShowDetail, _, cx| this.set_view(View::Detail, cx)))
            .on_action(cx.listener(|this, _: &ShowChart, _, cx| this.set_view(View::Chart, cx)))
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    this.load_path(path, window, cx);
                }
            }))
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(TitleBar::new().child(div().text_sm().child("PIA Dashboard")))
            .child(header)
            .child(body)
            .annotation_scope("Workspace")
    }
}
