//! Right-hand "Mitarbeiter" column (port of `index.html:147-180`): the
//! employee checkbox list. The Zeitraum switcher lives in the header
//! (`period_switcher`). Every change goes through `Entity<Dashboard>::update`
//! so the workspace and all tab bodies re-render from the one source of truth.

use gpui_annotations::AnnotateExt as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _, StyledExt as _,
    button::{Button, ButtonVariants as _},
    checkbox::Checkbox,
    h_flex, v_flex,
};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, div, px,
};

use super::workspace::Workspace;
use crate::model::dashboard::Dashboard;

pub fn render(dashboard: &Entity<Dashboard>, cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    let (employees, selected) = {
        let d = dashboard.read(cx);
        (
            d.employees.clone(),
            d.employees
                .iter()
                .map(|e| d.selected.contains(e))
                .collect::<Vec<_>>(),
        )
    };
    let selected_count = selected.iter().filter(|on| **on).count();
    let count_label = SharedString::from(format!("({selected_count}/{})", employees.len()));

    let all_dashboard = dashboard.clone();
    let none_dashboard = dashboard.clone();

    let checkboxes = employees.iter().zip(&selected).enumerate().map(|(i, (name, on))| {
        let dashboard = dashboard.clone();
        let employee = name.clone();
        Checkbox::new(SharedString::from(format!("emp-{i}")))
            .label(name.clone())
            .checked(*on)
            .on_change(move |checked, _, cx| {
                dashboard.update(cx, |d, cx| {
                    d.set_selected(&employee, *checked);
                    cx.notify();
                });
            })
    });

    v_flex()
        .id("filter-panel")
        .test_support()
        .w(px(300.))
        .h_full()
        .flex_shrink_0()
        .border_l_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .child(
            h_flex()
                .px_3()
                .py_3()
                .justify_between()
                .items_center()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().font_semibold().child("Mitarbeiter"))
                .child(
                    Button::new("filters-close")
                        .ghost()
                        .small()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, _, cx| this.set_filters_open(false, cx))),
                ),
        )
        .child(
            v_flex()
                .flex_1()
                .min_h_0()
                .p_3()
                .gap_4()
                .child(
                    v_flex()
                        .flex_1()
                        .min_h_0()
                        .gap_2()
                        .child(
                            h_flex()
                                .justify_between()
                                .items_center()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Mitarbeiter"),
                                )
                                .child(
                                    div()
                                        .id("employee-count")
                                        .test_support()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(cx.theme().primary)
                                        .aria_label(count_label.clone())
                                        .child(count_label),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("select-all")
                                        .outline()
                                        .small()
                                        .flex_1()
                                        .label("Alle")
                                        .on_click(move |_, _, cx| {
                                            all_dashboard.update(cx, |d, cx| {
                                                d.select_all();
                                                cx.notify();
                                            });
                                        }),
                                )
                                .child(
                                    Button::new("select-none")
                                        .outline()
                                        .small()
                                        .flex_1()
                                        .label("Keine")
                                        .on_click(move |_, _, cx| {
                                            none_dashboard.update(cx, |d, cx| {
                                                d.select_none();
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .id("employee-list")
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(
                                    div()
                                        .grid()
                                        .grid_cols(2)
                                        .gap_x_3()
                                        .gap_y_1()
                                        .children(checkboxes),
                                ),
                        ),
                ),
        )
        .annotation_scope("Workspace/Filters")
}
