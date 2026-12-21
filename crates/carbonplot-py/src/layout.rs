use crate::{
    scene3d::CarbonPlotScene3D,
    transport::{self, CarbonPlotPoints},
    value_error,
};
use numpy::{ndarray::Array2, IntoPyArray, PyReadwriteArray1};
use pyo3::{
    prelude::*,
    types::{PyAny, PyBytes, PyDict, PyTuple},
};

fn read_projection(value: &Bound<'_, PyAny>) -> PyResult<carbonplot_core::coordinates::Projection> {
    serde_json::from_value(transport::from_python(value)?).map_err(value_error)
}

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
    /// Fit contiguous NumPy float64 columns. Return slope, intercept, R² and RMSE.
    fn linear_fit(
        &self,
        x: numpy::PyReadonlyArray1<'_, f64>,
        y: numpy::PyReadonlyArray1<'_, f64>,
    ) -> PyResult<(f64, f64, f64, f64)> {
        let fit = carbonplot_core::science::linear_fit(carbonplot_core::main_plot::SeriesEntry {
            id: "numpy",
            name: "",
            x: x.as_slice().map_err(value_error)?,
            y: y.as_slice().map_err(value_error)?,
        })
        .map_err(value_error)?;
        Ok((fit.slope, fit.intercept, fit.r2, fit.rmse))
    }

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
        py.detach(|| {
            self.core
                .coordinate_map_json(projection_json, points_json, from_screen)
        })
        .map_err(value_error)
    }
    pub fn coordinate_map(
        &self,
        projection: &Bound<'_, PyAny>,
        points: Vec<[f64; 2]>,
        from_screen: bool,
    ) -> PyResult<Vec<Option<[f64; 2]>>> {
        let plan = read_projection(projection)?;
        plan.validate().map_err(value_error)?;
        Ok(projection
            .py()
            .detach(|| plan.map_points(&points, from_screen)))
    }
    pub fn scan_path_projection(
        &self,
        projection: &Bound<'_, PyAny>,
        points: Vec<[f64; 2]>,
    ) -> PyResult<(Vec<Option<[f64; 2]>>, Option<[[f64; 2]; 2]>)> {
        let plan = read_projection(projection)?;
        plan.validate().map_err(value_error)?;
        Ok(projection
            .py()
            .detach(|| (plan.scan_points(&points), plan.scan_gap())))
    }
    pub fn scan_series_candidates<'py>(
        &self,
        series: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        transport::scan_series_candidates(series)
    }
    pub fn selection_bounds(
        &self,
        projection: &Bound<'_, PyAny>,
        corners: [[f64; 2]; 2],
    ) -> PyResult<Option<[f64; 4]>> {
        let plan = read_projection(projection)?;
        carbonplot_core::navigation::box_bounds(plan, corners).map_err(value_error)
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
    #[pyo3(signature = (state, bounds, cached, inspection, interaction_ready))]
    fn _main_plot_navigation_frame(
        &mut self,
        state: &Bound<'_, PyAny>,
        bounds: &Bound<'_, PyAny>,
        cached: Option<(String, String)>,
        inspection: bool,
        interaction_ready: bool,
    ) -> PyResult<Option<((String, String), (String, String), bool, bool)>> {
        let state = transport::from_compatible_document(state)?;
        let bounds = transport::from_python(bounds)?;
        Ok(self
            .core
            .main_plot_navigation_frame(state, bounds, cached, inspection, interaction_ready)
            .map(|plan| (plan.frame, plan.data, plan.reuse, plan.preproject)))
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
        py.detach(|| {
            self.core
                .axis_plan_json(request_json, &crate::units::AdapterUnits)
        })
        .map_err(value_error)
    }
    #[pyo3(signature = (payload, horizontal, vertical, check_cancelled=None))]
    fn _axis_plan(
        &self,
        py: Python<'_>,
        payload: &Bound<'_, PyDict>,
        horizontal: bool,
        vertical: bool,
        check_cancelled: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        if let Some(check) = check_cancelled {
            check.call0()?;
        }
        let request = transport::axis_plan_input(payload, horizontal, vertical, check_cancelled)?;
        let plan = py
            .detach(|| self.core.axis_plan(&request, &crate::units::AdapterUnits))
            .map_err(value_error)?;
        if let Some(check) = check_cancelled {
            check.call0()?;
        }
        transport::to_python(py, &plan)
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
    pub fn legend_replicate_keys(
        &self,
        raw_keys: Vec<String>,
        source_names: Vec<String>,
        groups: Vec<Vec<String>>,
    ) -> Vec<String> {
        carbonplot_core::legend_layout::replicate_keys(&raw_keys, &source_names, &groups)
    }

    pub fn legend_order_indices(
        &self,
        keys: Vec<String>,
        order: Vec<String>,
    ) -> PyResult<Vec<usize>> {
        self.core
            .legend_order_indices(keys, order)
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
        py.detach(|| {
            self.core
                .science_plan_json(request_json, &crate::units::AdapterUnits)
        })
        .map_err(value_error)
    }
    #[pyo3(signature = (payload, check_cancelled=None))]
    fn _science_plan(
        &self,
        py: Python<'_>,
        payload: &Bound<'_, PyAny>,
        check_cancelled: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Py<PyAny>> {
        if let Some(check) = check_cancelled {
            check.call0()?;
        }
        let request = transport::from_plan_python(payload, check_cancelled)?;
        let plan = py
            .detach(|| {
                self.core
                    .science_plan(&request, &crate::units::AdapterUnits)
            })
            .map_err(value_error)?;
        if let Some(check) = check_cancelled {
            check.call0()?;
        }
        transport::to_python(py, &plan)
    }
    fn _write_render_plan(
        &self,
        py: Python<'_>,
        method: &str,
        source: std::path::PathBuf,
        destination: std::path::PathBuf,
    ) -> PyResult<()> {
        py.detach(|| {
            carbonplot_core::render_jobs::write_plan(
                &self.core,
                &crate::units::AdapterUnits,
                method,
                &source,
                &destination,
            )
        })
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::InvalidData {
                value_error(error)
            } else {
                error.into()
            }
        })
    }
    pub fn series_bindings_json(&self, state_json: &str, action_json: &str) -> PyResult<String> {
        self.core
            .series_bindings_json(state_json, action_json)
            .map_err(value_error)
    }
    pub fn series_bindings(
        &self,
        state: &Bound<'_, PyAny>,
        action: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let result = self
            .core
            .series_bindings(
                transport::from_python(state)?,
                transport::from_python(action)?,
            )
            .map_err(value_error)?;
        transport::to_python(state.py(), &result)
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
    pub fn plot_edit_config(
        &self,
        snapshot: &Bound<'_, PyAny>,
        defaults: &Bound<'_, PyAny>,
        series_count: usize,
    ) -> PyResult<Py<PyAny>> {
        let config = self
            .core
            .plot_edit_config(
                transport::from_python(snapshot)?,
                transport::from_python(defaults)?,
                series_count,
            )
            .map_err(value_error)?;
        transport::to_python(snapshot.py(), &config)
    }
    pub fn plot_edit_styles(
        &self,
        saved: &Bound<'_, PyAny>,
        saved_keys: Vec<String>,
        bindings: Vec<String>,
        current_bindings: Vec<String>,
        entry_ids: Vec<String>,
        palette: Vec<String>,
    ) -> PyResult<Py<PyAny>> {
        let value = transport::from_python(saved)?;
        let styles = value
            .as_array()
            .ok_or_else(|| value_error("Invalid saved CarbonPlot series styles"))?;
        let result = self
            .core
            .plot_edit_styles(
                styles,
                &saved_keys,
                &bindings,
                &current_bindings,
                &entry_ids,
                &palette,
            )
            .map_err(value_error)?;
        transport::to_python(saved.py(), &serde_json::Value::Array(result))
    }
    pub fn restore_panel_style(
        &self,
        saved: &Bound<'_, PyAny>,
        recipe: &Bound<'_, PyAny>,
        suggested: [String; 2],
        current_bindings: Vec<String>,
    ) -> PyResult<Py<PyAny>> {
        let updates = self
            .core
            .restore_panel_style(
                &transport::from_compatible_document(saved)?,
                &transport::from_compatible_document(recipe)?,
                suggested,
                &current_bindings,
            )
            .map_err(value_error)?;
        transport::to_python(saved.py(), &updates)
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
    pub fn apply_plot_edit(
        &self,
        snapshot: &Bound<'_, PyAny>,
        config: &Bound<'_, PyAny>,
        series: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let changes = self
            .core
            .apply_plot_edit(
                transport::from_python(snapshot)?,
                transport::from_python(config)?,
                transport::from_python(series)?,
            )
            .map_err(value_error)?;
        transport::to_python(snapshot.py(), &changes)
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
    pub fn cartesian_linear_ticks(
        &self,
        minimum: f64,
        maximum: f64,
        count: usize,
        step: f64,
        subdivisions: usize,
    ) -> (Vec<f64>, Vec<f64>) {
        carbonplot_core::axes::cartesian_linear_ticks(minimum, maximum, count, step, subdivisions)
    }
    #[pyo3(signature = (advanced, sized_text, title, top_x, gap, top_bounds, font_metrics, title_height, right_labels))]
    fn _cartesian_margins(
        &self,
        advanced: bool,
        sized_text: bool,
        title: bool,
        top_x: bool,
        gap: f64,
        top_bounds: [f64; 2],
        font_metrics: [f64; 3],
        title_height: f64,
        right_labels: Option<f64>,
    ) -> ([f64; 4], f64, f64, f64) {
        carbonplot_core::axes::cartesian_margins(
            advanced,
            sized_text,
            title,
            top_x,
            gap,
            top_bounds,
            font_metrics,
            title_height,
            right_labels,
        )
    }
    pub fn cartesian_log_ticks(
        &self,
        minimum: f64,
        maximum: f64,
        grid: bool,
    ) -> Option<Vec<(f64, bool)>> {
        carbonplot_core::axes::cartesian_log_ticks(minimum, maximum, grid)
    }
    pub fn cartesian_category_ticks(
        &self,
        minimum: f64,
        maximum: f64,
        count: usize,
        slots: usize,
    ) -> Vec<usize> {
        carbonplot_core::axes::cartesian_category_ticks(minimum, maximum, count, slots)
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
    pub fn plot_edit_range(
        &self,
        snapshot: &Bound<'_, PyAny>,
        axis: &str,
        range: [f64; 2],
        automatic: [f64; 4],
        reset: bool,
    ) -> PyResult<Py<PyAny>> {
        let changes = self
            .core
            .plot_edit_range(
                transport::from_python(snapshot)?,
                axis,
                range,
                automatic,
                reset,
            )
            .map_err(value_error)?;
        transport::to_python(snapshot.py(), &changes)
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
    pub fn panel_state(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        transport::to_python(py, &self.core.panel_state().map_err(value_error)?)
    }
    pub fn _workbook_panel_refresh_plan(
        &self,
        epoch: u64,
        analyzed: std::collections::HashMap<String, u64>,
        rendered: std::collections::HashMap<String, (u64, String)>,
    ) -> PyResult<Vec<(String, Option<String>)>> {
        self.core
            .workbook_panel_refresh_plan(epoch, &analyzed, &rendered)
            .map_err(value_error)
    }
    pub fn panel_export_plan(
        &self,
        grid: [i32; 2],
        gap: i32,
        panels: Vec<[i32; 4]>,
    ) -> carbonplot_core::layout::PanelExportPlan {
        self.core.panel_export_plan(grid, gap, &panels)
    }
    #[pyo3(signature=(grid, gap, enabled, active, panels))]
    fn _workbook_panel_export_plan(
        &self,
        grid: [i32; 2],
        gap: i32,
        enabled: bool,
        active: Option<&str>,
        panels: Vec<(String, i32, i32, Option<[i32; 2]>)>,
    ) -> PyResult<(Vec<usize>, carbonplot_core::layout::PanelExportPlan)> {
        self.core
            .workbook_panel_export_plan(grid, gap, enabled, active, &panels)
            .map_err(value_error)
    }
    pub fn panel_action(&mut self, request: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let result = self
            .core
            .panel_action(transport::from_compatible_document(request)?)
            .map_err(value_error)?;
        transport::to_python(request.py(), &result)
    }
    pub fn _workbook_series_change(
        &mut self,
        action: &str,
        request: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let result = self
            .core
            .workbook_series_change(action, transport::from_compatible_document(request)?)
            .map_err(value_error)?;
        transport::to_python(request.py(), &result)
    }
    pub fn restore_panel_settings(
        &mut self,
        py: Python<'_>,
        settings_json: &str,
    ) -> PyResult<Py<PyAny>> {
        self.core
            .restore_panel_settings(settings_json)
            .map_err(value_error)?;
        self.panel_state(py)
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
    pub fn contour_frame(
        &self,
        plot: [f64; 4],
        extent: [[f64; 2]; 2],
        reversed: [bool; 2],
    ) -> crate::paint::ContourFrame {
        crate::paint::ContourFrame::new(plot, extent, reversed)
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
    pub fn _navigate_workbook_axis_pools(
        &mut self,
        request: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        let result = self
            .core
            .navigate_workbook_axis_pools(transport::from_compatible_document(request)?)
            .map_err(value_error)?;
        transport::to_python(request.py(), &result)
    }
    pub fn _workbook_axis_pool_members(&self) -> Vec<&str> {
        self.core.workbook_axis_pool_members()
    }
    pub fn _resolve_workbook_panel_axes(&self, panels: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let result = self
            .core
            .resolve_workbook_panel_axes(transport::from_compatible_document(panels)?)
            .map_err(value_error)?;
        transport::to_python(panels.py(), &result)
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
        let points = sources
            .iter()
            .map(|source| {
                source
                    .borrow(py)
                    .xyz()
                    .ok_or_else(|| value_error("Expected retained XYZ samples"))
            })
            .collect::<PyResult<Vec<_>>>()?;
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
        if let Some((request, sources)) = transport::retained_xyz(payload)? {
            let result = py
                .detach(|| self.core.main_plot_retained_xyz(request, sources))
                .map_err(value_error)?;
            self.main_points = self
                .core
                .main_xyz_samples()
                .iter()
                .map(|samples| Py::new(py, CarbonPlotPoints::from_xyz_samples(samples)))
                .collect::<PyResult<_>>()?;
            let output = transport::to_python_render(py, &result)?;
            transport::attach_points(py, &output, &self.main_points)?;
            self.main_input_digest = Some(digest);
            return Ok(output);
        }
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
                        .map(if xyz {
                            CarbonPlotPoints::from_xyz_entry
                        } else {
                            CarbonPlotPoints::from_entry
                        })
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
        let result = py
            .detach(|| self.core.main_plot_style(config, styles, names))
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
    fn main_plot_paint_ordered_lines(
        &self,
        py: Python<'_>,
        mut pixels: PyReadwriteArray1<'_, u8>,
        extent: [i32; 2],
        clip: [i32; 4],
        domain: [f64; 4],
        plot: [f64; 4],
        scale: f64,
        pens: Vec<(usize, f64, u32, f64)>,
    ) -> PyResult<bool> {
        use carbonplot_core::paint::ordered_strokes::{paint, OrderedStroke, Samples, View};
        let destination = pixels.as_slice_mut().map_err(value_error)?;
        Ok(py.detach(|| {
            let strokes = pens
                .into_iter()
                .map(|(id, width, color, margin)| {
                    let path = self.core.main_native_path(id).ok()?;
                    let index = self.core.main_tile_index(id)?;
                    if path.len() != index.source_count() {
                        return None;
                    }
                    Some(OrderedStroke {
                        samples: Samples::Retained(path),
                        color: color.to_le_bytes(),
                        width,
                        margin,
                    })
                })
                .collect::<Option<Vec<_>>>();
            strokes.is_some_and(|strokes| {
                paint(
                    destination,
                    View {
                        extent,
                        clip,
                        domain,
                        plot,
                        scale,
                    },
                    &strokes,
                )
                .is_some()
            })
        }))
    }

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
    fn _main_line_source<'py>(
        &self,
        py: Python<'py>,
        index: usize,
        count: usize,
    ) -> PyResult<
        Option<(
            Bound<'py, numpy::PyArray1<f64>>,
            Bound<'py, numpy::PyArray1<f64>>,
            Bound<'py, numpy::PyArray1<isize>>,
            bool,
            bool,
            Option<(
                Bound<'py, numpy::PyArray1<f64>>,
                Bound<'py, numpy::PyArray1<f64>>,
            )>,
            Option<(f64, f64)>,
        )>,
    > {
        let source = py
            .detach(|| self.core.main_line_source(index, count))
            .map_err(value_error)?;
        Ok(source.map(|source| {
            (
                source.x.into_pyarray(py),
                source.y.into_pyarray(py),
                source.breaks.into_pyarray(py),
                source.ordered,
                source.backwards_run,
                source
                    .block_bounds
                    .map(|(low, high)| (low.into_pyarray(py), high.into_pyarray(py))),
                source.y_bounds,
            )
        }))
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

    fn _label_layout_cancellable(
        &self,
        py: Python<'_>,
        markers: &Bound<'_, PyAny>,
        candidates: &Bound<'_, PyAny>,
        plot: [f64; 4],
        check_cancelled: Py<PyAny>,
    ) -> PyResult<Vec<(usize, [f64; 4])>> {
        let check = check_cancelled.bind(py);
        check.call0()?;
        let mut marker_data = Vec::new();
        for (index, marker) in markers.try_iter()?.enumerate() {
            if index % 4096 == 0 {
                check.call0()?;
            }
            marker_data.push(marker?.extract()?);
        }
        let mut candidate_data = Vec::new();
        for (index, candidate) in candidates.try_iter()?.enumerate() {
            if index % 4096 == 0 {
                check.call0()?;
            }
            candidate_data.push(candidate?.extract()?);
        }
        py.detach(|| {
            carbonplot_core::labels::layout_checked(marker_data, candidate_data, plot, &mut || {
                Python::attach(|py| check_cancelled.bind(py).call0().map(|_| ()))
            })
        })
    }
}
