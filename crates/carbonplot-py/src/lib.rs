#![allow(clippy::too_many_arguments, clippy::type_complexity)]
use pyo3::prelude::*;
use std::path::PathBuf;
mod analysis;
#[cfg(windows)]
mod emf;
mod gpu3d;
mod inspection;
mod layout;
mod legend;
mod library;
mod navigation;
mod paint;
mod picking;
#[cfg(all(windows, target_arch = "x86_64"))]
mod qt_stroke;
mod scene3d;
mod transport;
mod units;
mod workbook;

const CAPABILITIES: &[&str] = &[
    "carbon_plot_analyze_json",
    "carbon_plot_parse_text_json",
    "carbon_plot_heatmap_colors",
    "carbon_plot_heatmap_pick_cells",
    "carbon_plot_box_zoom",
    "carbon_plot_gpu3d_payload",
    "CarbonPlotLayout",
    "CarbonPlotWorkbook",
    "CarbonPlotScene3D",
];

#[pyfunction]
fn carbonplot_abi_version() -> u32 {
    1
}

#[pyfunction]
fn carbonplot_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pyfunction]
fn carbonplot_capabilities() -> Vec<&'static str> {
    CAPABILITIES.to_vec()
}

fn value_error(error: impl ToString) -> PyErr {
    pyo3::exceptions::PyValueError::new_err(error.to_string())
}

#[pyfunction(signature = (mode, chart, display, saved_bars, saved_direction))]
fn _carbon_plot_replicate_error_policy(
    mode: &str,
    chart: &str,
    display: &str,
    saved_bars: Option<bool>,
    saved_direction: Option<&str>,
) -> (bool, bool, bool, bool) {
    let policy = carbonplot_core::axes::replicate_error_policy(
        mode,
        chart,
        display,
        saved_bars,
        saved_direction,
    );
    (
        policy.bars_visible,
        policy.uses_saved_direction,
        policy.horizontal_extent,
        policy.vertical_extent,
    )
}

#[pyfunction]
fn _carbon_plot_fit_value_label(
    bounds: [f64; 4],
    glyph_size: [f64; 2],
    clip: [f64; 4],
) -> Option<([f64; 4], [f64; 4])> {
    carbonplot_core::labels::fit_value_label(bounds, glyph_size, clip)
}

#[pyfunction(signature = (candidates, placed, legend))]
fn _carbon_plot_visible_value_labels(
    py: Python<'_>,
    candidates: Vec<[f64; 4]>,
    placed: Vec<[f64; 4]>,
    legend: Option<[f64; 4]>,
) -> Vec<usize> {
    py.detach(|| carbonplot_core::labels::visible_value_labels(&candidates, placed, legend))
}

#[pyfunction]
fn _carbon_plot_marker_geometry(
    shape: i64,
    center: [f64; 2],
    radius: f64,
) -> (Option<[f64; 4]>, Vec<[f64; 2]>) {
    use carbonplot_core::markers::{geometry, Geometry};
    match geometry(shape, center, radius) {
        Geometry::Circle => (None, Vec::new()),
        Geometry::Rectangle(rectangle) => (Some(rectangle), Vec::new()),
        Geometry::Polygon(vertices) => (None, vertices),
    }
}

#[pyfunction]
fn _carbon_plot_workspace_marker_style(shape: &str, size: f64) -> Option<(u8, f64)> {
    carbonplot_core::markers::workspace_style(shape, size)
}

#[pyfunction]
fn _carbon_plot_workspace_marker_stride(total: usize, requested: usize) -> usize {
    carbonplot_core::markers::workspace_stride(total, requested)
}

#[pyfunction(signature=(series, fits, only, exclude))]
fn _carbon_plot_fit_routes(
    series: Vec<String>,
    fits: Vec<(String, i64)>,
    only: Option<std::collections::BTreeSet<String>>,
    exclude: Option<std::collections::BTreeSet<String>>,
) -> Vec<(usize, i64)> {
    carbonplot_core::fit_overlay::routes(&series, &fits, only.as_ref(), exclude.as_ref())
}

#[pyfunction]
fn _carbon_plot_fit_annotations(
    series: Vec<(String, String)>,
    fits: Vec<(String, i64, String, f64)>,
) -> Vec<(i64, String)> {
    carbonplot_core::fit_overlay::annotation_lines(&series, &fits)
}

#[pyfunction]
fn _carbon_plot_workbook_export_stem(banner: &str) -> String {
    carbonplot_core::export::workbook_stem(banner)
}

#[pyfunction]
fn _carbon_plot_workbook_export_target(
    suffix: &str,
    selected: &str,
    formats: Vec<(String, String, Vec<String>)>,
) -> Option<(String, Option<String>)> {
    carbonplot_core::export::workbook_target(suffix, selected, &formats)
        .map(|(format, extension)| (format.into(), extension.map(str::to_owned)))
}

#[pyfunction(signature = (destination, staged, dpi=None))]
fn _carbon_plot_publish_export(
    py: Python<'_>,
    destination: PathBuf,
    staged: PathBuf,
    dpi: Option<i64>,
) -> PyResult<()> {
    py.detach(|| carbonplot_core::export::publish(&destination, &staged, dpi))
        .map_err(Into::into)
}

#[pyfunction(signature = (destination, render, svg=false))]
fn _carbon_plot_stage_export(
    py: Python<'_>,
    destination: PathBuf,
    render: &Bound<'_, PyAny>,
    svg: bool,
) -> PyResult<()> {
    let stage = py.detach(|| {
        if svg {
            carbonplot_core::export::StagedExport::for_svg(destination)
        } else {
            carbonplot_core::export::StagedExport::new(destination)
        }
    })?;
    let dpi = render.call1((stage.output(),))?.extract::<Option<i64>>()?;
    py.detach(|| stage.finish(dpi)).map_err(Into::into)
}

#[pymodule]
fn carbonplot_native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(_carbon_plot_fit_value_label, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_replicate_error_policy, m)?)?;
    m.add_function(wrap_pyfunction!(
        transport::_carbon_plot_axis_plan_points,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        transport::_carbon_plot_linear_axis_inputs,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_visible_value_labels, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_marker_geometry, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_workspace_marker_style, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_workspace_marker_stride, m)?)?;
    legend::register(m)?;
    m.add_class::<picking::ScreenHitIndex>()?;
    m.add_function(wrap_pyfunction!(_carbon_plot_fit_routes, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_fit_annotations, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_publish_export, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_stage_export, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_workbook_export_stem, m)?)?;
    m.add_function(wrap_pyfunction!(_carbon_plot_workbook_export_target, m)?)?;
    m.add_function(wrap_pyfunction!(carbonplot_abi_version, m)?)?;
    m.add_function(wrap_pyfunction!(carbonplot_version, m)?)?;
    m.add_function(wrap_pyfunction!(carbonplot_capabilities, m)?)?;
    m.add_function(wrap_pyfunction!(analysis::carbon_plot_analyze_json, m)?)?;
    m.add_function(wrap_pyfunction!(analysis::carbon_plot_parse_text_json, m)?)?;
    m.add_class::<analysis::MatrixInput>()?;
    m.add_class::<transport::CurveLabelInputs>()?;
    m.add_class::<transport::CurveProjection>()?;
    m.add_class::<transport::StackedBars>()?;
    m.add_function(wrap_pyfunction!(library::_carbon_plot_library_datasets, m)?)?;
    m.add_function(wrap_pyfunction!(
        library::input::_carbon_plot_matrix_cells,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::carbon_plot_heatmap_colors, m)?)?;
    m.add_function(wrap_pyfunction!(paint::carbon_plot_heatmap_pick_cells, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_heatmap_layout, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_hairline, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_outline, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_raster_stroked_polyline,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_clip_mask, m)?)?;
    m.add_class::<paint::PainterClipCapture>()?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_strip_schedule, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_share_strip_projection,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_strip_workers, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_raster_stroke_colors,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_stop_colors, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_argb, m)?)?;
    m.add_class::<paint::ContourPalette>()?;
    m.add_class::<paint::ContourLabelLayout>()?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_clip_bounds, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_wide_pens_eligible, m)?)?;
    m.add_class::<paint::RasterProjectedRun>()?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_decode_linear_runs, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_decode_qt_replay_runs,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_encode_linear_contour,
        m
    )?)?;
    m.add_class::<paint::RasterLinePolicy>()?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_dash_pattern, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_pen_dash_defaults, m)?)?;
    m.add_class::<paint::RasterSeriesProjection>()?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_project_line, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_strip_plan, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_viewport_parts, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_fill_path, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_fill_vertical_gradient,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_fill_gradient_rect, m)?)?;
    #[cfg(all(windows, target_arch = "x86_64"))]
    m.add("_CARBON_PLOT_QT_STROKE_ABI", qt_stroke::QT_STROKE_ABI)?;
    #[cfg(all(windows, target_arch = "x86_64"))]
    m.add_function(wrap_pyfunction!(
        qt_stroke::_carbon_plot_raster_qt_stroke,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_bars, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_raster_heatmap, m)?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_heatmap_colorbar, m)?)?;
    m.add_function(wrap_pyfunction!(
        paint::_carbon_plot_heatmap_value_label,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(paint::_carbon_plot_matrix_frame, m)?)?;
    #[cfg(windows)]
    m.add_function(wrap_pyfunction!(emf::_carbon_plot_record_emf_path, m)?)?;
    #[cfg(windows)]
    m.add_function(wrap_pyfunction!(emf::_carbon_plot_record_emf_outline, m)?)?;
    #[cfg(windows)]
    m.add_function(wrap_pyfunction!(
        emf::_carbon_plot_record_emf_dashed_outline,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(navigation::carbon_plot_box_zoom, m)?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_refresh_view_bounds,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_linked_view_plan,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_resolve_axis_groups,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_normalized_view_transform,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_supports_view_transform,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(inspection::_carbon_plot_display_value, m)?)?;
    m.add_function(wrap_pyfunction!(
        inspection::_carbon_plot_inspector_text,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(inspection::_carbon_plot_hover_text, m)?)?;
    m.add_function(wrap_pyfunction!(navigation::_carbon_plot_pan_bounds, m)?)?;
    m.add_function(wrap_pyfunction!(
        navigation::_carbon_plot_wheel_zoom_bounds,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(gpu3d::carbon_plot_gpu3d_payload, m)?)?;
    m.add_class::<layout::CarbonPlotLayout>()?;
    m.add_class::<workbook::CarbonPlotWorkbook>()?;
    m.add_class::<scene3d::CarbonPlotScene3D>()?;
    m.add_function(wrap_pyfunction!(scene3d::_carbon_plot_3d_series_styles, m)?)?;
    m.add_function(wrap_pyfunction!(scene3d::_carbon_plot_xyz_request, m)?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_matrix_3d_axis_limits,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_category_ticks,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_visible_axis_ticks,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_colorbar_layout,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_axis_tick_label_box,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_axis_title_placement,
        m
    )?)?;
    m.add_function(wrap_pyfunction!(
        scene3d::_carbon_plot_3d_fit_axis_title,
        m
    )?)?;
    Ok(())
}
