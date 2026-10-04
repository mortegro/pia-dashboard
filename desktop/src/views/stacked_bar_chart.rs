//! Stacked bar chart for the Übersicht's Verlauf chart: one column per sub-period, one segment per employee.
//! gpui-component has no stacked bars, so this is a hand-written `Plot` built from the same
//! primitives `BarChart` uses (`Stack` for the segment ranges, `Bar` per series, `PlotAxis`,
//! `Grid`, `Tooltip`). Port of the stacked columns in `renderChartView` (`js/app.js`).

use gpui_kit::component::{
    ActiveTheme as _,
    plot::{
        AxisText, Grid, IntoPlot, Plot, PlotAxis, PlotHover, PlotLabel, TooltipState, axis_gutter,
        label::{TEXT_GAP, TEXT_HEIGHT, TEXT_SIZE, Text, measure_text_width},
        scale::{Scale, ScaleBand, ScaleLinear},
        shape::{Bar, Stack, StackPoint},
        tooltip::{CrossLine, Tooltip},
    },
};
use gpui_kit::{
    AnyElement, App, Bounds, ElementId, Hsla, IntoElement as _, Pixels, Point, SharedString, Size,
    TextAlign, Window, point, px,
};

use crate::model::dashboard::ChartBar;
use crate::model::dates::fmt_euro;

/// Value-axis ticks, from the largest total down to zero.
const VALUE_TICKS: usize = 5;
/// Least width of the value-axis label gutter (same as `BarChart`).
const MIN_VALUE_GAP: f32 = 32.;
const MAX_BAND_WIDTH: f32 = 48.;
const PADDING_INNER: f32 = 0.4;
const PADDING_OUTER: f32 = 0.2;
/// How far columns other than the hovered one fade (same as `BarChart`).
const HOVER_DIM: f32 = 0.45;

/// One stacked column per [`ChartBar`]; `series` lists the employees bottom to top with their colors.
#[derive(IntoPlot)]
pub struct StackedBarChart {
    bars: Vec<ChartBar>,
    series: Vec<(String, Hsla)>,
    /// Width of the value-axis label gutter, measured in `prepaint`.
    value_gap: f32,
    hover: Option<ColumnHover>,
}

#[derive(Clone, Copy)]
struct ColumnHover {
    /// Horizontal center of the highlight band, gliding between columns.
    center: f32,
    /// How far the hover has faded in.
    focus: f32,
}

/// The column layout for one bounds size, shared by paint, hit-testing and the tooltip.
struct Layout {
    band: ScaleBand<usize>,
    value: ScaleLinear<f64>,
    /// Pixel y of the zero line.
    baseline: f32,
    /// Pixel y of the largest total.
    far: f32,
}

impl StackedBarChart {
    pub fn new(bars: Vec<ChartBar>, series: Vec<(String, Hsla)>) -> Self {
        Self {
            bars,
            series,
            value_gap: MIN_VALUE_GAP,
            hover: None,
        }
    }

    fn max_total(&self) -> f64 {
        self.bars.iter().map(|b| b.total).fold(0., f64::max)
    }

    /// Value-axis tick labels and their fraction of the way from `far` to `baseline`.
    fn value_ticks(&self) -> impl Iterator<Item = (SharedString, f32)> + use<> {
        let max = self.max_total();
        let steps = (VALUE_TICKS - 1) as f64;
        (0..VALUE_TICKS).map(move |i| {
            let share = i as f64 / steps;
            (fmt_euro(max - max * share).into(), share as f32)
        })
    }

    fn layout(&self, bounds: Bounds<Pixels>) -> Layout {
        let width = (bounds.size.width.as_f32() - self.value_gap).max(0.);
        let baseline = bounds.size.height.as_f32() - axis_gutter(px(TEXT_SIZE));
        // Keep one line of text clear above the tallest column for its total.
        let far = TEXT_HEIGHT + TEXT_GAP;
        Layout {
            band: ScaleBand::new(0..self.bars.len(), [0., width])
                .max_band_width(MAX_BAND_WIDTH)
                .padding_inner(PADDING_INNER)
                .padding_outer(PADDING_OUTER),
            value: ScaleLinear::new(
                self.bars.iter().map(|b| b.total).chain([0.]),
                [baseline, far],
            ),
            baseline,
            far,
        }
    }

    /// The plot area right of the value-axis gutter; columns are laid out relative to it.
    fn plot_bounds(&self, bounds: Bounds<Pixels>) -> Bounds<Pixels> {
        Bounds {
            origin: bounds.origin + point(px(self.value_gap), px(0.)),
            size: Size::new(bounds.size.width - px(self.value_gap), bounds.size.height),
        }
    }
}

impl Plot for StackedBarChart {
    fn prepaint(
        &mut self,
        _bounds: Bounds<Pixels>,
        window: &mut Window,
        _cx: &mut App,
    ) -> Vec<AnyElement> {
        self.value_gap = self
            .value_ticks()
            .map(|(label, _)| measure_text_width(&label, px(TEXT_SIZE), window) + TEXT_GAP * 2.)
            .fold(MIN_VALUE_GAP, f32::max);
        vec![]
    }

    fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        if self.bars.is_empty() {
            return;
        }
        let theme = cx.theme();
        let (border, grid_color, muted, foreground) = (
            theme.border,
            theme.chart_grid,
            theme.muted_foreground,
            theme.foreground,
        );
        let Layout {
            band,
            value,
            baseline,
            far,
        } = self.layout(bounds);
        let band_width = band.band_width();
        let plot_bounds = self.plot_bounds(bounds);
        let tick_y = |share: f32| far + (baseline - far) * share;

        // Dashed grid at every value tick except the zero line, which the axis draws.
        let ticks: Vec<_> = self.value_ticks().collect();
        Grid::new()
            .stroke(grid_color)
            .dash_array(&[px(4.), px(2.)])
            .y(ticks[..ticks.len() - 1].iter().map(|(_, share)| px(tick_y(*share))))
            .paint(&plot_bounds, window);

        // Value-axis labels in the gutter, right-aligned against the plot.
        PlotAxis::new()
            .y_axis(false)
            .y(px(self.value_gap - TEXT_GAP * 2.))
            .y_label(ticks.iter().map(|(label, share)| {
                AxisText::new(label.clone(), px(tick_y(*share)), muted).align(TextAlign::Right)
            }))
            .paint(&bounds, window, cx);

        // Zero line with the period labels under each column.
        PlotAxis::new()
            .stroke(border)
            .x(px(baseline))
            .x_label(self.bars.iter().enumerate().filter_map(|(ix, bar)| {
                let x = band.tick(&ix)? + band_width / 2.;
                Some(AxisText::new(bar.short_label.clone(), px(x), muted).align(TextAlign::Center))
            }))
            .paint(&plot_bounds, window, cx);

        // The hovered column keeps its color while the others fade, by distance from
        // the gliding highlight band (in plot coordinates, so minus the gutter).
        let hover = self.hover.map(|h| ColumnHover {
            center: h.center - self.value_gap,
            ..h
        });
        let step = band.step().max(f32::EPSILON);
        let emphasis = move |frame: Bounds<f32>| -> f32 {
            let Some(hover) = hover else {
                return 1.;
            };
            let center = frame.origin.x + frame.size.width / 2.;
            let distance = ((center - hover.center).abs() / step).min(1.);
            1. - HOVER_DIM * hover.focus * distance
        };

        // One `Bar` per employee, each segment from the stack's y0 to y1.
        let stacked = Stack::new()
            .data(self.bars.iter().cloned().enumerate())
            .keys(self.series.iter().map(|(name, _)| name.clone()))
            .value(|(_, bar): &(usize, ChartBar), key| Some(bar.amount_for(key) as f32))
            .series();
        for (series, (_, color)) in stacked.into_iter().zip(&self.series) {
            let color = *color;
            let (cross_band, base_scale, top_scale) = (band.clone(), value.clone(), value.clone());
            Bar::new()
                .data(series.points)
                .band_width(band_width)
                .cross(move |p: &StackPoint<(usize, ChartBar)>| cross_band.tick(&p.data.0))
                .base(move |p| base_scale.tick(&(p.y0 as f64)).unwrap_or(baseline))
                // Empty segments are skipped rather than drawn as hairlines.
                .value(move |p| (p.y1 > p.y0).then(|| top_scale.tick(&(p.y1 as f64))).flatten())
                .fill(move |_, frame, _| color.opacity(emphasis(frame)))
                .paint(&plot_bounds, window, cx);
        }

        // Column totals above each non-empty column.
        let totals = self
            .bars
            .iter()
            .enumerate()
            .filter(|(_, bar)| bar.total > 0.)
            .filter_map(|(ix, bar)| {
                let x = band.tick(&ix)? + band_width / 2.;
                let top = value.tick(&bar.total)?;
                Some(
                    Text::new(fmt_euro(bar.total), point(x, top - TEXT_HEIGHT), foreground)
                        .align(TextAlign::Center),
                )
            })
            .collect();
        PlotLabel::new(totals).paint(&plot_bounds, window, cx);
    }

    fn id(&self) -> Option<ElementId> {
        Some("stacked-bar-chart".into())
    }

    fn tooltip_state(
        &self,
        position: Point<Pixels>,
        bounds: Bounds<Pixels>,
        _cx: &App,
    ) -> Option<TooltipState> {
        let layout = self.layout(bounds);
        // No tooltip over the value-axis gutter or the period labels.
        let x = position.x.as_f32() - self.value_gap;
        if x < 0. || position.y.as_f32() > layout.baseline {
            return None;
        }
        let index = layout.band.nearest_index(x);
        self.bars.get(index)?;
        let center = layout.band.tick(&index)? + layout.band.band_width() / 2. + self.value_gap;
        Some(TooltipState::new(index, point(px(center), position.y), vec![]))
    }

    fn hover(&mut self, hover: Option<&PlotHover>, window: &mut Window, cx: &mut App) {
        self.hover = hover.map(|hover| {
            let target = hover.state().cross_line.x;
            let center = hover.glide(("stacked-bar-chart", "band"), target, window, cx);
            ColumnHover {
                center: center.as_f32(),
                focus: hover.progress(),
            }
        });
    }

    fn tooltip(
        &self,
        state: &TooltipState,
        cursor: Point<Pixels>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<AnyElement> {
        let bar = self.bars.get(state.index)?;
        let layout = self.layout(bounds);
        let center = self.hover.map_or(state.cross_line, |hover| {
            point(px(hover.center), state.cross_line.y)
        });
        let cross_line = CrossLine::new(center)
            .span(0., layout.baseline)
            .band(px(layout.band.band_width()));

        // Rows read top to bottom like the segments: last series first.
        let tooltip = self
            .series
            .iter()
            .rev()
            .filter_map(|(name, color)| {
                let amount = bar.amount_for(name);
                (amount > 0.).then(|| (*color, name.clone(), fmt_euro(amount)))
            })
            .fold(
                Tooltip::new(cursor, bounds.size)
                    .glide(false)
                    .gap(px(8.))
                    .cross_line(cross_line)
                    .title(bar.period.label.clone()),
                |tooltip, (color, name, amount)| tooltip.row(color, name, amount),
            )
            .plain_row("Gesamt", fmt_euro(bar.total));
        Some(tooltip.into_any_element())
    }
}
