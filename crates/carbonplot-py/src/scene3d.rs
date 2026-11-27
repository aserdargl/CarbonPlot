use crate::value_error;
use pyo3::{prelude::*, types::PyBytes};
#[pyclass]
pub struct CarbonPlotScene3D {
    pub(crate) core: carbonplot_core::scene3d::Scene3D,
}
#[pymethods]
impl CarbonPlotScene3D {
    #[new]
    fn new(py: Python<'_>, input_json: &str) -> PyResult<Self> {
        py.detach(|| carbonplot_core::scene3d::Scene3D::new(input_json))
            .map(|core| Self { core })
            .map_err(value_error)
    }
    #[staticmethod]
    fn contour_grid(
        py: Python<'_>, x: Vec<f64>, y: Vec<f64>, z: Vec<f64>,
        values: numpy::PyReadonlyArray1<'_, f64>, level: f64,
    ) -> PyResult<(Vec<[f64; 3]>, Vec<[usize; 3]>)> {
        let values = values.as_slice()?;
        py.detach(|| carbonplot_core::isosurface::contour([&x,&y,&z],values,level))
            .map_err(value_error)
    }
    fn camera_json(&self) -> String {
        self.core.camera_json()
    }
    #[getter]
    fn depth_ready(&self) -> bool {
        self.core.depth_ready()
    }
    fn ensure_frame(
        &mut self,
        py: Python<'_>,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
    ) -> PyResult<()> {
        py.detach(|| {
            self.core
                .ensure_frame(camera_json, width, height, style_json)
        })
        .map_err(value_error)
    }
    fn labels_json(&mut self, labels_json: &str) -> PyResult<()> {
        self.core.labels_json(labels_json).map_err(value_error)
    }
    fn gpu_camera_json(&mut self, camera_json: &str) -> PyResult<()> {
        self.core.gpu_camera_json(camera_json).map_err(value_error)
    }
    fn navigate_json(&mut self, action: &str, dx: f64, dy: f64) -> PyResult<String> {
        self.core.navigate_json(action, dx, dy).map_err(value_error)
    }
    #[pyo3(signature=(camera_json,width,height,style_json,vector=false))]
    fn frame_json(
        &mut self,
        py: Python<'_>,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
        vector: bool,
    ) -> PyResult<String> {
        py.detach(|| {
            self.core
                .frame_json(camera_json, width, height, style_json, vector)
        })
        .map_err(value_error)
    }
    fn raster_frame<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyBytes>> {
        let bytes = py
            .detach(|| self.core.raster_frame_bytes())
            .map_err(value_error)?;
        Ok(PyBytes::new(py, bytes))
    }
    fn pick_json(&self, py: Python<'_>, x: f64, y: f64, radius: f64) -> PyResult<String> {
        py.detach(|| self.core.pick_json(x, y, radius)).map_err(value_error)
    }
    fn mesh_indices<'py>(&self, py: Python<'py>) -> (Bound<'py, PyBytes>,Bound<'py, PyBytes>,Bound<'py, PyBytes>) {
        let (triangles, lines, series) = py.detach(|| self.core.mesh_indices());
        (PyBytes::new(py,&triangles),PyBytes::new(py,&lines),PyBytes::new(py,&series))
    }
    fn projected_vertices<'py>(&self, py: Python<'py>) -> PyResult<(Bound<'py, PyBytes>,Bound<'py, PyBytes>)> {
        let (points,colors) = py.detach(|| self.core.projected_vertices()).map_err(value_error)?;
        Ok((PyBytes::new(py,&points),PyBytes::new(py,&colors)))
    }
    fn statistics_json(&self) -> String {
        self.core.statistics_json()
    }
}
