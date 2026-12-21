use crate::value_error;
use carbonplot_core::scene3d;
use pyo3::{
    exceptions::PyZeroDivisionError,
    prelude::*,
    types::{PyBytes, PyDict, PyFloat, PyInt, PyList, PySlice},
};

type SeriesStyles = (
    Vec<String>,
    Vec<Option<[f64; 2]>>,
    Vec<Vec<[u16; 4]>>,
    Vec<f64>,
    Vec<f64>,
);

#[pyfunction(signature = (colors, accents, styles, ratio))]
pub fn _carbon_plot_3d_series_styles(
    py: Python<'_>,
    colors: Vec<[u8; 4]>,
    accents: Vec<Vec<[u8; 3]>>,
    styles: Option<&Bound<'_, PyAny>>,
    ratio: f64,
) -> PyResult<SeriesStyles> {
    if colors.len() != accents.len() {
        return Err(value_error("Every 3D series needs a pattern color list"));
    }
    let empty = PyDict::new(py).into_any();
    let style_count = styles.map(PyAnyMethods::len).transpose()?.unwrap_or(0);
    let (mut shapes, mut dashes, mut pattern_colors, mut widths, mut sizes) =
        SeriesStyles::default();
    for (i, (color, shades)) in colors.into_iter().zip(accents).enumerate() {
        let style = match styles {
            Some(styles) if i < style_count => styles.get_item(i)?,
            _ => empty.clone(),
        };
        let marker = style.call_method1("get", ("marker", &empty))?;
        let shape: String = marker.call_method1("get", ("shape", "circle"))?.extract()?;
        let width = style.call_method1("get", ("width", 1.3))?.extract()?;
        let size = marker.call_method1("get", ("size", 7))?.extract()?;
        let (shape, [width, size], shades) =
            scene3d::series_style(&shape, [width, size], color[3], &shades, ratio);
        let code = style.call_method1("get", ("style", 1))?;
        let saved = style.call_method1("get", ("dash",))?;
        let saved = (!saved.is_none()).then_some(&saved);
        let dash = crate::paint::_carbon_plot_dash_pattern(py, &code, saved, 1, ratio)?;
        shapes.push(shape.to_owned());
        dashes.push(dash.map(|(pattern, _)| pattern));
        // PyO3 converts u8 arrays to bytes, while the material expects JSON color arrays.
        pattern_colors.push(
            shades
                .into_iter()
                .map(|shade| shade.map(u16::from))
                .collect(),
        );
        if styles.is_some() {
            widths.push(width);
            sizes.push(size);
        }
    }
    if styles.is_none() {
        widths.push(1.3 * ratio);
        sizes.push(7. * ratio);
    }
    Ok((shapes, dashes, pattern_colors, widths, sizes))
}

fn xyz_points<'py>(py: Python<'py>, series: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyList>> {
    let empty = PyList::empty(py);
    let source = series.call_method1("get", ("points", empty))?;
    let mut rows = Vec::new();
    let mut points = Vec::new();
    for (index, row) in source.try_iter()?.enumerate() {
        let row = row?;
        let slot = row
            .call_method1("get", ("source_index", index))?
            .extract()?;
        let coords = [
            row.call_method1("get", ("x",))?,
            row.call_method1("get", ("y",))?,
            row.call_method1("get", ("z",))?,
        ];
        let mut valid = true;
        for value in &coords {
            if !(value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>())
                || !value.extract::<f64>()?.is_finite()
            {
                valid = false;
                break;
            }
        }
        rows.push((slot, valid));
        points.push(coords);
    }
    let output = PyList::empty(py);
    for slot in scene3d::indexed_xyz_slots(&rows).map_err(value_error)? {
        if let Some(i) = slot {
            output.append(PyList::new(py, &points[i])?)?;
        } else {
            output.append(py.None())?;
        }
    }
    Ok(output)
}

#[pyfunction]
pub fn _carbon_plot_xyz_request<'py>(
    py: Python<'py>,
    analysis_series: &Bound<'py, PyAny>,
    retained: bool,
    plot_type: &Bound<'py, PyAny>,
    limits: &Bound<'py, PyAny>,
    labels: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let series = PyList::empty(py);
    for source in analysis_series.try_iter()? {
        let source = source?;
        let record = PyDict::new(py);
        record.set_item("id", source.call_method1("get", ("id", ""))?.str()?)?;
        record.set_item("name", source.call_method1("get", ("name", ""))?)?;
        let points = if retained {
            PyList::empty(py)
        } else {
            xyz_points(py, &source)?
        };
        record.set_item("points", points)?;
        series.append(record)?;
    }
    let modes = [0, 1, 2, 12];
    let mut mode = None;
    for kind in modes {
        if plot_type.eq(kind)? {
            mode = Some(kind);
            break;
        }
    }
    let camera = PyDict::new(py);
    camera.set_item("yaw", -55.)?;
    camera.set_item("pitch", 25.)?;
    let request = PyDict::new(py);
    request.set_item("series", series)?;
    request.set_item("mode", scene3d::xyz_mode(mode))?;
    request.set_item("limits", limits)?;
    request.set_item("camera", camera)?;
    request.set_item("labels", labels)?;
    Ok(request)
}

#[pyfunction]
pub fn _carbon_plot_matrix_3d_axis_limits<'py>(
    bounds: &Bound<'py, PyAny>,
    numeric: [bool; 2],
    manual_view: bool,
    linked: [bool; 2],
) -> PyResult<Option<Bound<'py, PyList>>> {
    let Some(offsets) = scene3d::matrix_axis_limit_offsets(numeric, manual_view, linked) else {
        return Ok(None);
    };
    let py = bounds.py();
    let limits = PyList::empty(py);
    for offset in offsets {
        if let Some(offset) = offset {
            let offset = offset as isize;
            limits.append(bounds.get_item(PySlice::new(py, offset, offset + 2, 1))?)?;
        } else {
            limits.append(py.None())?;
        }
    }
    Ok(Some(limits))
}

#[pyfunction]
pub fn _carbon_plot_3d_category_ticks(
    start: [f64; 4],
    end: [f64; 4],
    limits: [f64; 2],
    values: Vec<f64>,
) -> PyResult<Vec<(usize, [f64; 2])>> {
    let mut ticks = Vec::new();
    for (index, value) in values.into_iter().enumerate() {
        if let Some(point) = scene3d::project_category_tick(start, end, limits, value)
            .map_err(PyZeroDivisionError::new_err)?
        {
            ticks.push((index, point));
        }
    }
    Ok(ticks)
}

#[pyfunction]
pub fn _carbon_plot_3d_visible_axis_ticks(
    ticks: Vec<([f64; 2], bool)>,
    ratio: f64,
) -> Vec<(usize, [f64; 2])> {
    scene3d::visible_axis_ticks(&ticks, ratio)
}

#[pyfunction]
pub fn _carbon_plot_3d_colorbar_layout(
    size: [f64; 2],
    widest_label: f64,
    label_count: usize,
) -> (f64, [f64; 4], Vec<f64>) {
    scene3d::colorbar_layout(size, widest_label, label_count)
}

#[pyfunction]
pub fn _carbon_plot_3d_axis_tick_label_box(
    vertical: bool,
    position: [f64; 2],
    normal: [f64; 2],
    text_size: [f64; 2],
) -> ([f64; 4], bool) {
    scene3d::axis_tick_label_box(vertical, position, normal, text_size)
}

#[pyfunction]
pub fn _carbon_plot_3d_axis_title_placement(
    vertical: bool,
    center: [f64; 2],
    normal: [f64; 2],
    gap: f64,
    ticks: [f64; 2],
    refined_title: Option<[f64; 2]>,
) -> ([f64; 2], f64) {
    scene3d::axis_title_placement(vertical, center, normal, gap, ticks, refined_title)
}

#[pyfunction]
pub fn _carbon_plot_3d_fit_axis_title(
    vertical: bool,
    center: [f64; 2],
    title_width: f64,
    canvas_size: [f64; 2],
) -> [f64; 2] {
    scene3d::fit_axis_title(vertical, center, title_width, canvas_size)
}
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
        py: Python<'_>,
        x: Vec<f64>,
        y: Vec<f64>,
        z: Vec<f64>,
        values: numpy::PyReadonlyArray1<'_, f64>,
        level: f64,
    ) -> PyResult<(Vec<[f64; 3]>, Vec<[usize; 3]>)> {
        let values = values.as_slice()?;
        py.detach(|| carbonplot_core::isosurface::contour([&x, &y, &z], values, level))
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
        py.detach(|| self.core.pick_json(x, y, radius))
            .map_err(value_error)
    }
    fn mesh_indices<'py>(
        &self,
        py: Python<'py>,
    ) -> (
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
        Bound<'py, PyBytes>,
    ) {
        let (triangles, lines, series) = py.detach(|| self.core.mesh_indices());
        (
            PyBytes::new(py, &triangles),
            PyBytes::new(py, &lines),
            PyBytes::new(py, &series),
        )
    }
    fn projected_vertices<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<(Bound<'py, PyBytes>, Bound<'py, PyBytes>)> {
        let (points, colors) = py
            .detach(|| self.core.projected_vertices())
            .map_err(value_error)?;
        Ok((PyBytes::new(py, &points), PyBytes::new(py, &colors)))
    }
    fn statistics_json(&self) -> String {
        self.core.statistics_json()
    }
}
