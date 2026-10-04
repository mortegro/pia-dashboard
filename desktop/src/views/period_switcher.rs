//! Zeitraum switcher in the middle of the header: W/M/Q/J granularity buttons
//! and the previous/next period navigation around the current period label.
//! Every change goes through `Entity<Dashboard>::update`, so the tab bodies
//! re-render from the one source of truth.

use gpui_annotations::AnnotateExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
};
use gpui_kit::{
    App, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use crate::model::dashboard::Dashboard;
use crate::model::dates::Granularity;

pub fn render(dashboard: &Entity<Dashboard>, cx: &App) -> impl IntoElement + use<> {
    let (granularity, index, period_count, period_label) = {
        let d = dashboard.read(cx);
        (
            d.granularity,
            d.period_index,
            d.periods.len(),
            d.current_period()
                .map_or_else(|| "–".to_string(), |p| p.label.clone()),
        )
    };
    let period_label = SharedString::from(period_label);

    let granularity_button =
        |id: &'static str, text: &'static str, tooltip: &'static str, g: Granularity| {
            let dashboard = dashboard.clone();
            Button::new(id)
                .label(text)
                .tooltip(tooltip)
                .selected(granularity == g)
                .on_click(move |_, _, cx| {
                    dashboard.update(cx, |d, cx| {
                        d.set_granularity(g);
                        cx.notify();
                    });
                })
        };

    let prev_dashboard = dashboard.clone();
    let next_dashboard = dashboard.clone();

    h_flex()
        .id("period-switcher")
        .flex_shrink_0()
        .gap_3()
        .items_center()
        .child(
            ButtonGroup::new("granularity")
                .outline()
                .compact()
                .small()
                .children([
                    granularity_button("gran-week", "W", "Woche", Granularity::Week),
                    granularity_button("gran-month", "M", "Monat", Granularity::Month),
                    granularity_button("gran-quarter", "Q", "Quartal", Granularity::Quarter),
                    granularity_button("gran-year", "J", "Jahr", Granularity::Year),
                ]),
        )
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(
                    Button::new("prev-period")
                        .ghost()
                        .small()
                        .icon(IconName::ChevronLeft)
                        .tooltip("Vorheriger Zeitraum (⌘[)")
                        .disabled(index == 0)
                        .on_click(move |_, _, cx| {
                            prev_dashboard.update(cx, |d, cx| {
                                if d.prev_period() {
                                    cx.notify();
                                }
                            });
                        }),
                )
                .child(
                    div()
                        .id("period-label")
                        .test_support()
                        .min_w(px(160.))
                        .text_sm()
                        .font_medium()
                        .text_center()
                        .aria_label(period_label.clone())
                        .child(period_label),
                )
                .child(
                    Button::new("next-period")
                        .ghost()
                        .small()
                        .icon(IconName::ChevronRight)
                        .tooltip("Nächster Zeitraum (⌘])")
                        .disabled(index + 1 >= period_count)
                        .on_click(move |_, _, cx| {
                            next_dashboard.update(cx, |d, cx| {
                                if d.next_period() {
                                    cx.notify();
                                }
                            });
                        }),
                ),
        )
        .annotation_scope("Workspace/Zeitraum")
}
