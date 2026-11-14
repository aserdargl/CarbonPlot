use crate::{scene3d::CarbonPlotScene3D, value_error};
use pyo3::{prelude::*, types::PyBytes};
#[pyfunction]
pub fn carbon_plot_gpu3d_payload<'py>(
    py: Python<'py>,
    scene: PyRef<'py, CarbonPlotScene3D>,
    style_json: &str,
) -> PyResult<(String, Bound<'py, PyBytes>)> {
    let (metadata, bytes) =
        carbonplot_core::gpu3d::payload(&scene.core, style_json).map_err(value_error)?;
    Ok((metadata, PyBytes::new(py, &bytes)))
}
