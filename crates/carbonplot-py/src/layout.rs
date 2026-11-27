use crate::{
    scene3d::CarbonPlotScene3D,
    transport::{self, CarbonPlotPoints},
    value_error,
};
use numpy::{ndarray::Array2, IntoPyArray};
use pyo3::{
    prelude::*,
    types::{PyAny, PyBytes},
};
#[pyclass]
pub struct CarbonPlotLayout {
    core: carbonplot_core::layout::LayoutCore,
    main_input_digest: Option<[u8; 32]>,
    #[pyo3(get)]
    main_transport_conversions: u64,
    main_points: Vec<Py<CarbonPlotPoints>>,
}
#[pymethods]
impl CarbonPlotLayout {
    #[new]
    fn new() -> Self {
        Self {
            core: carbonplot_core::layout::LayoutCore::new(),
            main_input_digest: None,
            main_transport_conversions: 0,
            main_points: Vec::new(),
        }
    }
    pub fn validate_3d_state_json(&self, state_json: &str) -> PyResult<String> {
        self.core
            .validate_3d_state_json(state_json)
            .map_err(value_error)
    }
    pub fn scene_3d_raster_plan(
        &self,
        width: f64,
        height: f64,
        dpr: f64,
        export_scale: f64,
        antialias: bool,
        interacting: bool,
    ) -> PyResult<(usize, usize, f64)> {
        self.core
            .scene_3d_raster_plan(width, height, dpr, export_scale, antialias, interacting)
            .map_err(value_error)
    }
    pub fn set_annotations_json(
        &mut self,
        panel: &str,
        annotations_json: &str,
    ) -> PyResult<String> {
        self.core
            .set_annotations_json(panel, annotations_json)
            .map_err(value_error)
    }
    pub fn object_identity(&self) -> String {
        self.core.object_identity()
    }
    pub fn coordinate_map_json(
        &self,
        py: Python<'_>,
        projection_json: &str,
        points_json: &str,
        from_screen: bool,
    ) -> PyResult<String> {
        py.detach(|| self.core.coordinate_map_json(projection_json, points_json, from_screen))
            .map_err(value_error)
    }
    pub fn series_identity_json(&self, graph: &str, series_json: &str) -> PyResult<String> {
        self.core
            .series_identity_json(graph, series_json)
            .map_err(value_error)
    }
    #[pyo3(signature = (state_json, data_layer=false))]
    pub fn main_plot_screen_key(
        &self,
        state_json: &str,
        data_layer: bool,
    ) -> PyResult<Option<String>> {
        self.core
            .main_plot_screen_key(state_json, data_layer)
            .map_err(value_error)
    }
    pub fn main_plot_grid(
        &self,
        axis: &str,
        minimum: f64,
        maximum: f64,
        width: f64,
        height: f64,
    ) -> PyResult<(Vec<f64>, Vec<f64>)> {
        self.core
            .main_plot_grid(axis, minimum, maximum, width, height)
            .map_err(value_error)
    }
    pub fn main_plot_shared_origin_labels(&self, x: [f64; 4], y: [f64; 4]) -> bool {
        self.core.main_plot_shared_origin_labels(x, y)
    }
    pub fn main_plot_tick_label(&self, value: f64, axis: &str) -> PyResult<String> {
        self.core
            .main_plot_tick_label(value, axis)
            .map_err(value_error)
    }
    pub fn main_plot_snapshot_json(&mut self, request_json: &str) -> PyResult<String> {
        self.main_input_digest = None;
        self.core
            .main_plot_snapshot_json(request_json)
            .map_err(value_error)
    }
    pub fn main_plot_view_json(&mut self, camera_json: &str) -> PyResult<String> {
        self.main_input_digest = None;
        self.core
            .main_plot_view_json(camera_json)
            .map_err(value_error)
    }
    #[pyo3(signature = (config_json, styles_json, names=None))]
    pub fn main_plot_style_json(
        &mut self,
        config_json: &str,
        styles_json: &str,
        names: Option<Vec<String>>,
    ) -> PyResult<String> {
        self.main_input_digest = None;
        self.core
            .main_plot_style_json(config_json, styles_json, names)
            .map_err(value_error)
    }
    pub fn axis_plan_json(&self, py: Python<'_>, request_json: &str) -> PyResult<String> {
        py.detach(|| self.core.axis_plan_json(request_json, &crate::units::AdapterUnits))
            .map_err(value_error)
    }
    pub fn legend_row_height(&self, font_height: f64) -> PyResult<f64> {
        self.core
            .legend_row_height(font_height)
            .map_err(value_error)
    }
    pub fn legend_drag_delta(&self, delta: [f64; 2], dpr: f64) -> PyResult<(f64, f64)> {
        self.core.legend_drag_delta(delta, dpr).map_err(value_error)
    }
    pub fn legend_size(
        &self,
        requested: [f64; 2],
        viewport: [f64; 2],
        minimum: [f64; 2],
    ) -> PyResult<(f64, f64)> {
        self.core
            .legend_size(requested, viewport, minimum)
            .map_err(value_error)
    }
    pub fn legend_keys_json(&self, definitions_json: &str) -> PyResult<Vec<String>> {
        self.core
            .legend_keys_json(definitions_json)
            .map_err(value_error)
    }
    #[pyo3(signature = (keys, order, selected=None, first=true))]
    pub fn legend_order(
        &self,
        keys: Vec<String>,
        order: Vec<String>,
        selected: Option<Vec<String>>,
        first: bool,
    ) -> PyResult<Vec<String>> {
        self.core
            .legend_order(keys, order, selected, first)
            .map_err(value_error)
    }
    pub fn science_plan_json(&self, py: Python<'_>, request_json: &str) -> PyResult<String> {
        py.detach(|| self.core.science_plan_json(request_json, &crate::units::AdapterUnits))
            .map_err(value_error)
    }
    pub fn series_bindings_json(&self, state_json: &str, action_json: &str) -> PyResult<String> {
        self.core
            .series_bindings_json(state_json, action_json)
            .map_err(value_error)
    }
    pub fn plot_edit_config_json(
        &self,
        snapshot_json: &str,
        defaults_json: &str,
    ) -> PyResult<String> {
        self.core
            .plot_edit_config_json(snapshot_json, defaults_json)
            .map_err(value_error)
    }
    pub fn apply_plot_edit_json(
        &self,
        snapshot_json: &str,
        config_json: &str,
        series_json: &str,
    ) -> PyResult<String> {
        self.core
            .apply_plot_edit_json(snapshot_json, config_json, series_json)
            .map_err(value_error)
    }
    pub fn plot_edit_zero_bounds(
        &self,
        bounds: [f64; 4],
        config_json: &str,
        numeric_x: bool,
        log_x: bool,
        log_y: bool,
    ) -> PyResult<[f64; 4]> {
        self.core
            .plot_edit_zero_bounds(bounds, config_json, numeric_x, log_x, log_y)
            .map_err(value_error)
    }
    pub fn plot_edit_ticks_json(
        &self,
        minimum: f64,
        maximum: f64,
        step: f64,
        subdivisions: usize,
    ) -> String {
        self.core
            .plot_edit_ticks_json(minimum, maximum, step, subdivisions)
    }
    pub fn plot_edit_range_json(
        &self,
        snapshot_json: &str,
        axis: &str,
        range_json: &str,
        automatic_json: &str,
        reset: bool,
    ) -> PyResult<String> {
        self.core
            .plot_edit_range_json(snapshot_json, axis, range_json, automatic_json, reset)
            .map_err(value_error)
    }
    #[getter]
    pub fn panel_limit(&self) -> usize {
        self.core.panel_limit()
    }
    #[getter]
    pub fn grid_shape(&self) -> (usize, usize) {
        self.core.grid_shape()
    }
    #[getter]
    pub fn placements(&self) -> Vec<(String, usize, usize)> {
        self.core.placements()
    }
    pub fn set_grid(&mut self, rows: usize, columns: usize) -> PyResult<String> {
        self.core.set_grid(rows, columns).map_err(value_error)
    }
    pub fn set_rows(&mut self, rows: usize) -> PyResult<String> {
        self.core.set_rows(rows).map_err(value_error)
    }
    pub fn set_columns(&mut self, columns: usize) -> PyResult<String> {
        self.core.set_columns(columns).map_err(value_error)
    }
    pub fn snapshot_json(&self) -> PyResult<String> {
        self.core.snapshot_json().map_err(value_error)
    }
    #[pyo3(signature = (labels, cell_edges, manual=None))]
    pub fn matrix_axis_json(
        &self,
        labels: Vec<String>,
        cell_edges: bool,
        manual: Option<[f64; 2]>,
    ) -> String {
        self.core.matrix_axis_json(labels, cell_edges, manual)
    }
    pub fn workspace_snapshot_json(&self, analysis_json: &str) -> PyResult<String> {
        self.core
            .workspace_snapshot_json(analysis_json)
            .map_err(value_error)
    }
    pub fn save_active_json(&mut self, recipe_json: &str) -> PyResult<String> {
        self.core.save_active_json(recipe_json).map_err(value_error)
    }
    pub fn set_enabled(&mut self, enabled: bool) -> PyResult<String> {
        self.core.set_enabled(enabled).map_err(value_error)
    }
    pub fn add_panel(&mut self) -> PyResult<String> {
        self.core.add_panel().map_err(value_error)
    }
    pub fn select_panel(&mut self, id: &str) -> PyResult<String> {
        self.core.select_panel(id).map_err(value_error)
    }
    pub fn remove_panel(&mut self, id: &str) -> PyResult<String> {
        self.core.remove_panel(id).map_err(value_error)
    }
    pub fn workbook_axis_pools_json(&mut self, request_json: &str) -> PyResult<String> {
        self.core
            .workbook_axis_pools_json(request_json)
            .map_err(value_error)
    }
    pub fn swap_panels(&mut self, source: &str, target: &str) -> PyResult<String> {
        self.core.swap_panels(source, target).map_err(value_error)
    }
    pub fn assign_series_json(&mut self, request_json: &str) -> PyResult<String> {
        self.core
            .assign_series_json(request_json)
            .map_err(value_error)
    }
    pub fn arrange_series_json(&mut self, request_json: &str) -> PyResult<String> {
        self.core
            .arrange_series_json(request_json)
            .map_err(value_error)
    }
    pub fn restore_json(&mut self, document_json: &str) -> PyResult<String> {
        self.core.restore_json(document_json).map_err(value_error)
    }

    fn create_scene_3d(&self, py: Python<'_>, input_json: &str) -> PyResult<CarbonPlotScene3D> {
        py.detach(|| self.core.create_scene_3d(input_json))
            .map(|core| CarbonPlotScene3D { core })
            .map_err(value_error)
    }

    fn create_retained_xyz_scene(
        &self,
        py: Python<'_>,
        metadata: &str,
        sources: Vec<Py<CarbonPlotPoints>>,
    ) -> PyResult<CarbonPlotScene3D> {
        let points = sources.iter().map(|source| {
            source.borrow(py).xyz().ok_or_else(|| value_error("Expected retained XYZ samples"))
        }).collect::<PyResult<Vec<_>>>()?;
        py.detach(|| carbonplot_core::scene3d::Scene3D::from_indexed_points(metadata, &points))
            .map(|core| CarbonPlotScene3D { core })
            .map_err(value_error)
    }
    fn presentation_profile_json(&self, theme: &str) -> String {
        if theme == "sidebar" {
            return serde_json::json!({
                "control_height":25,"gap":5,"label_width":75,"footer_inset":15,
                "panel":"#F2F2F2","surface":"#FAFAFA","border":"#D0D0D0",
                "text":"#333333","muted":"#666666","selection":"#E2E2E2",
                "button_bottom":"#E6E6E6","button_border":"#B8B8B8",
                "button_active":"#555555","button_pressed":"#D9D9D9"
            })
            .to_string();
        }
        self.core.presentation_profile_json(theme)
    }
    fn main_plot_snapshot(
        &mut self,
        py: Python<'_>,
        payload: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        self.main_input_digest = None;
        let request = transport::from_python(payload)?;
        let result = py
            .detach(|| self.core.main_plot_snapshot(request))
            .map_err(value_error)?;
        transport::to_python(py, &result)
    }
    fn main_plot_render_snapshot(
        &mut self,
        py: Python<'_>,
        payload: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let digest = transport::fingerprint(payload)?;
        if self.main_input_digest == Some(digest) {
            if let Some(result) = self.core.main_result() {
                let output = transport::to_python_render(py, result)?;
                transport::attach_points(py, &output, &self.main_points)?;
                return Ok(output);
            }
        }
        self.main_input_digest = None;
        self.main_transport_conversions = self.main_transport_conversions.wrapping_add(1);
        if let Some((request, points)) = transport::ordered_line(payload)? {
            let result = py
                .detach(|| self.core.main_plot_ordered_line(request, &points))
                .map_err(value_error)?;
            let entry = &self.core.main_request().unwrap()["entries"][0];
            let retained_points = py.detach(|| CarbonPlotPoints::from_ordered_line(entry, &points));
            self.main_points = vec![Py::new(py, retained_points)?];
            let output = transport::to_python_render(py, &result)?;
            transport::attach_points(py, &output, &self.main_points)?;
            self.main_input_digest = Some(digest);
            return Ok(output);
        }
        let request = transport::from_python(payload)?;
        let (result, reused) = py
            .detach(|| {
                let reused = self.core.main_request() == Some(&request)
                    && self
                        .core
                        .main_result()
                        .is_some_and(|r| r["result"]["main_scene"]["native_points"] == true);
                self.core
                    .main_plot_render_snapshot(request)
                    .map(|result| (result, reused))
            })
            .map_err(value_error)?;
        let output = transport::to_python_render(py, &result)?;
        if !reused {
            let scene = &result["result"]["main_scene"];
            let xyz = scene["retained_xyz"] == true;
            self.main_points = if xyz || scene["native_points"] == true {
                let entries = self.core.main_request().unwrap()["entries"]
                    .as_array()
                    .unwrap();
                py.detach(|| {
                    entries
                        .iter()
                        .map(if xyz { CarbonPlotPoints::from_xyz_entry } else { CarbonPlotPoints::from_entry })
                        .collect::<Vec<_>>()
                })
                .into_iter()
                .map(|points| Py::new(py, points))
                .collect::<PyResult<_>>()?
            } else {
                Vec::new()
            };
        }
        transport::attach_points(py, &output, &self.main_points)?;
        self.main_input_digest = Some(digest);
        Ok(output)
    }
    #[pyo3(signature = (config, styles, names=None))]
    fn main_plot_style(
        &mut self,
        py: Python<'_>,
        config: &Bound<'_, PyAny>,
        styles: &Bound<'_, PyAny>,
        names: Option<Vec<String>>,
    ) -> PyResult<Py<PyAny>> {
        self.main_input_digest = None;
        let config = transport::from_python(config)?;
        let styles = transport::from_python(styles)?;
        let result = py.detach(|| self.core.main_plot_style(config, styles, names))
            .map_err(value_error)?;
        let output = transport::to_python_render(py, &result)?;
        let scene = &result["result"]["main_scene"];
        if scene["native_points"] == true || scene["retained_xyz"] == true {
            transport::attach_points(py, &output, &self.main_points)?;
        }
        Ok(output)
    }
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1074-1079,1146-1173,1194-1201
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
    // Owned core accessors replace private source fields; codec owns Qt bytes.
    fn main_plot_tiles(
        &self,
        py: Python<'_>,
        index: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        dpr: f64,
        margin: f64,
    ) -> PyResult<Option<Vec<(f64, f64, Py<PyBytes>)>>> {
        let points = self.core.main_native_path(index).map_err(value_error)?;
        let tile_index = self.core.main_tile_index(index);
        Ok(py
            .detach(|| {
                carbonplot_qt_codec::indexed_tiles(points, tile_index, domain, plot, dpr, margin)
            })
            .map(|tiles| {
                tiles
                    .into_iter()
                    .map(|(left, right, bytes)| (left, right, PyBytes::new(py, &bytes).unbind()))
                    .collect()
            }))
    }
    #[pyo3(signature = (index, domain, plot, clip_margin=None))]
    fn main_plot_path<'py>(
        &self,
        py: Python<'py>,
        index: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let bytes = py
            .detach(|| {
                self.core
                    .main_plot_path(index, domain, plot, clip_margin)
                    .map(|(elements, last_move)| {
                        carbonplot_qt_codec::encode_elements(&elements, last_move)
                    })
            })
            .map_err(value_error)?;
        Ok(PyBytes::new(py, &bytes))
    }
    fn main_plot_marker_picture(
        &self,
        py: Python<'_>,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        margin: f64,
        template: &[u8],
    ) -> PyResult<Option<Py<PyBytes>>> {
        let request = self
            .core
            .main_request()
            .ok_or_else(|| pyo3::exceptions::PyValueError::new_err("No main scene"))?;
        let bytes = py.detach(|| {
            let (shape, points) =
                carbonplot_core::paint::marker_points(request, series, domain, plot, Some(margin));
            carbonplot_qt_codec::marker_picture(template, &points, &shape)
        });
        Ok(bytes.map(|bytes| PyBytes::new(py, &bytes).unbind()))
    }
    #[pyo3(signature = (series, domain, plot, clip_margin=None))]
    fn main_plot_markers<'py>(
        &self,
        py: Python<'py>,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        clip_margin: Option<f64>,
    ) -> PyResult<(String, Bound<'py, numpy::PyArray2<f64>>)> {
        let (shape, points) = py
            .detach(|| {
                self.core
                    .main_plot_markers(series, domain, plot, clip_margin)
            })
            .map_err(value_error)?;
        let array = Array2::from_shape_vec((points.len() / 2, 2), points)
            .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
        Ok((shape, array.into_pyarray(py)))
    }
    fn main_plot_marker_stamp<'py>(
        &self,
        py: Python<'py>,
        series: usize,
        domain: [f64; 4],
        plot: [f64; 4],
        margin: f64,
        sprite: &[u8],
        sprite_size: [usize; 2],
        anchor: [f64; 2],
        size: [usize; 2],
        dpr: f64,
    ) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let bytes = py
            .detach(|| {
                self.core.main_plot_marker_stamp(
                    series,
                    domain,
                    plot,
                    margin,
                    sprite,
                    sprite_size,
                    anchor,
                    size,
                    dpr,
                )
            })
            .map_err(value_error)?;
        Ok(bytes.map(|b| PyBytes::new(py, &b)))
    }
    fn main_plot_pick(
        &self,
        py: Python<'_>,
        domain: [f64; 4],
        plot: [f64; 4],
        position: [f64; 2],
        radius: f64,
    ) -> PyResult<Option<(usize, usize, f64, f64, f64, f64)>> {
        py.detach(|| self.core.main_plot_pick(domain, plot, position, radius))
            .map_err(value_error)
    }
    fn label_layout(
        &self,
        py: Python<'_>,
        markers: Vec<[f64; 2]>,
        candidates: Vec<(f64, f64, String, f64)>,
        plot: [f64; 4],
    ) -> Vec<(usize, [f64; 4])> {
        py.detach(|| self.core.label_layout(markers, candidates, plot))
    }
}
