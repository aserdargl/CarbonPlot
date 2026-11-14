use crate::value_error;
use pyo3::prelude::*;
#[pyfunction]
pub fn carbon_plot_analyze_json(request_json: &str) -> PyResult<String> {
    carbonplot_core::analysis::carbon_plot_analyze_json(request_json).map_err(value_error)
}
#[pyfunction]
pub fn carbon_plot_parse_text_json(text: &str) -> PyResult<String> {
    carbonplot_core::analysis::carbon_plot_parse_text_json(text).map_err(value_error)
}
