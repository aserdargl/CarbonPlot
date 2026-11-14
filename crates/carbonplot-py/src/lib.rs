#![allow(clippy::too_many_arguments, clippy::type_complexity)]
use pyo3::prelude::*;
mod analysis;
mod gpu3d;
mod layout;
mod navigation;
mod paint;
mod scene3d;
mod transport;
mod unit_catalog;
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

#[pymodule]
fn carbonplot_native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(carbonplot_abi_version, m)?)?;
    m.add_function(wrap_pyfunction!(carbonplot_version, m)?)?;
    m.add_function(wrap_pyfunction!(carbonplot_capabilities, m)?)?;
    m.add_function(wrap_pyfunction!(analysis::carbon_plot_analyze_json, m)?)?;
    m.add_function(wrap_pyfunction!(analysis::carbon_plot_parse_text_json, m)?)?;
    m.add_function(wrap_pyfunction!(paint::carbon_plot_heatmap_colors, m)?)?;
    m.add_function(wrap_pyfunction!(paint::carbon_plot_heatmap_pick_cells, m)?)?;
    m.add_function(wrap_pyfunction!(navigation::carbon_plot_box_zoom, m)?)?;
    m.add_function(wrap_pyfunction!(gpu3d::carbon_plot_gpu3d_payload, m)?)?;
    m.add_class::<layout::CarbonPlotLayout>()?;
    m.add_class::<workbook::CarbonPlotWorkbook>()?;
    m.add_class::<scene3d::CarbonPlotScene3D>()?;
    Ok(())
}
