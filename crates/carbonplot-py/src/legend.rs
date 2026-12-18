use carbonplot_core::legend_layout;
use pyo3::prelude::*;

type PaintRun = ([f64; 4], [f64; 4], f64, [f64; 4], [[f64; 2]; 2], [f64; 2]);

fn paint_run(run: legend_layout::LegendPaintRun) -> PaintRun {
    (
        run.hit,
        run.text,
        run.elide_width,
        run.bar,
        run.line,
        run.marker,
    )
}

#[pyclass(name = "_CarbonPlotLegendGrid", frozen)]
struct LegendGrid(legend_layout::LegendGrid);

#[pymethods]
impl LegendGrid {
    #[new]
    fn new(
        count: usize,
        grid: [i64; 2],
        compact: bool,
        fill_rows: bool,
        font_height: f64,
        gaps: [f64; 4],
    ) -> Self {
        Self(legend_layout::LegendGrid::new(
            count,
            grid,
            compact,
            fill_rows,
            font_height,
            gaps,
        ))
    }
    fn bounds(&self, plot: [f64; 4], text_width: f64, at_left: bool, at_bottom: bool) -> [f64; 4] {
        self.0.bounds(plot, text_width, at_left, at_bottom)
    }
    fn runs(&self, rect: [f64; 4], placed: bool) -> Vec<([f64; 4], [f64; 4])> {
        self.0.runs(rect, placed)
    }

    fn paint_runs(&self, rect: [f64; 4], placed: bool) -> Vec<PaintRun> {
        self.0
            .paint_runs(rect, placed)
            .into_iter()
            .map(paint_run)
            .collect()
    }
}

#[pyfunction]
fn _carbon_plot_simple_legend_count(count: usize, height: f64, row: f64, styled: bool) -> usize {
    legend_layout::simple_count(count, height, row, styled)
}

#[pyfunction]
fn _carbon_plot_simple_legend_bounds(
    plot: [f64; 4],
    text_width: f64,
    count: usize,
    row_height: f64,
    styled: bool,
    at_left: bool,
) -> [f64; 4] {
    legend_layout::simple_bounds(plot, text_width, count, row_height, styled, at_left)
}

#[pyfunction]
fn _carbon_plot_simple_legend_runs(
    origin: [f64; 2],
    width: f64,
    count: usize,
    row_height: f64,
    styled: bool,
) -> Vec<PaintRun> {
    legend_layout::simple_paint_runs(origin, width, count, row_height, styled)
        .into_iter()
        .map(paint_run)
        .collect()
}

#[pyfunction]
fn _carbon_plot_legend_visible_origin(
    origin: [f64; 2],
    size: [f64; 2],
    viewport: [f64; 2],
    inset: f64,
) -> [f64; 2] {
    legend_layout::visible_origin(origin, size, viewport, inset)
}

#[pyfunction]
fn _carbon_plot_legend_placed_origin(
    plot: [f64; 4],
    size: [f64; 2],
    offset: [f64; 2],
    margins: [f64; 2],
    anchors: [i8; 2],
    viewport: [f64; 2],
    inset: f64,
) -> [f64; 2] {
    legend_layout::placed_origin(plot, size, offset, margins, anchors, viewport, inset)
}

#[pyfunction]
fn _carbon_plot_legend_gutters(
    plot: [f64; 4],
    margins: [f64; 2],
    anchors: [i8; 2],
    viewport: [f64; 2],
) -> [f64; 4] {
    legend_layout::reserve_gutters(plot, margins, anchors, viewport)
}

#[pyfunction(signature=(raw, size, span, initial, side, snap, lines))]
fn _carbon_plot_legend_magnetic_axis(
    raw: f64,
    size: f64,
    span: f64,
    initial: f64,
    side: Option<i32>,
    snap: Option<f64>,
    lines: Vec<f64>,
) -> (f64, i32, Option<f64>, bool) {
    legend_layout::magnetic_axis(raw, size, span, initial, side, snap, &lines)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<LegendGrid>()?;
    module.add_function(wrap_pyfunction!(_carbon_plot_legend_pick_row, module)?)?;
    module.add_function(wrap_pyfunction!(
        _carbon_plot_legend_resize_distance,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        _carbon_plot_legend_resize_geometry,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_simple_legend_count, module)?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_simple_legend_bounds, module)?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_simple_legend_runs, module)?)?;
    module.add_function(wrap_pyfunction!(
        _carbon_plot_legend_visible_origin,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_legend_placed_origin, module)?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_legend_gutters, module)?)?;
    module.add_function(wrap_pyfunction!(_carbon_plot_legend_magnetic_axis, module)?)
}

#[pyfunction]
fn _carbon_plot_legend_pick_row(rows: Vec<[f64; 4]>, position: [f64; 2]) -> Option<usize> {
    legend_layout::pick_row(&rows, position)
}

#[pyfunction]
fn _carbon_plot_legend_resize_distance(rect: [f64; 4], position: [f64; 2]) -> f64 {
    legend_layout::resize_handle_distance(rect, position)
}

#[pyfunction]
fn _carbon_plot_legend_resize_geometry(
    origin: [f64; 2],
    position: [f64; 2],
    rect: [f64; 4],
    plot: [f64; 4],
    minimum: [f64; 2],
    start_distance: f64,
) -> PyResult<Option<[f64; 4]>> {
    legend_layout::resize_geometry(origin, position, rect, plot, minimum, start_distance)
        .map_err(crate::value_error)
}
