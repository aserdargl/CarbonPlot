use crate::value_error;
use pyo3::prelude::*;
#[pyfunction]
pub fn carbon_plot_box_zoom(
    projection_json: &str,
    corners: [[f64; 2]; 2],
) -> PyResult<Option<[f64; 4]>> {
    carbonplot_core::navigation::carbon_plot_box_zoom(projection_json, corners).map_err(value_error)
}
