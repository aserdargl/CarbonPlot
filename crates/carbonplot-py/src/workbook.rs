use crate::{transport, value_error};
use carbonplot_core::layout::{merge_workbook_preferences, WORKBOOK_PREFERENCE_KEYS};
use carbonplot_core::workbook::WorkbookActionImpact;
use pyo3::{
    class::{PyTraverseError, PyVisit},
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyString},
};
use serde_json::{Map, Value};

mod graphcalc;

fn preference_fields(mapping: &Bound<'_, PyDict>) -> PyResult<Map<String, Value>> {
    let mut fields = Map::new();
    for &key in WORKBOOK_PREFERENCE_KEYS {
        let Some(value) = mapping.get_item(key)? else {
            continue;
        };
        if value.is_instance_of::<PyFloat>() && !value.extract::<f64>()?.is_finite() {
            continue;
        }
        if value.is_none()
            || value.is_instance_of::<PyString>()
            || value.is_instance_of::<PyBool>()
            || value.is_instance_of::<PyInt>()
            || value.is_instance_of::<PyFloat>()
        {
            fields.insert(key.to_owned(), transport::from_python(&value)?);
        }
    }
    Ok(fields)
}
#[pyclass]
pub struct CarbonPlotWorkbook {
    core: carbonplot_core::workbook::WorkbookCore,
    host_snapshot: Option<Py<PyAny>>,
}

impl CarbonPlotWorkbook {
    fn can_reuse(&self, action: &Bound<'_, PyAny>, previous: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Some(snapshot) = self.host_snapshot.as_ref() else {
            return Ok(false);
        };
        if !previous.is(snapshot.bind(previous.py())) {
            return Ok(false);
        }
        let Ok(action) = action.cast_exact::<PyDict>() else {
            return Ok(false);
        };
        if action.len() != 2 {
            return Ok(false);
        }
        let (Some(command), Some(id)) = (action.get_item("action")?, action.get_item("id")?) else {
            return Ok(false);
        };
        let active = self.core.active_sheet();
        if active.is_empty() || !command.eq("select")? || !id.eq(active)? {
            return Ok(false);
        }
        previous
            .get_item("document")?
            .get_item("active")?
            .eq(active)
    }

    fn make_host_snapshot(&mut self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let state = transport::to_python(py, &self.core.snapshot_value())?;
        self.host_snapshot = Some(state.clone_ref(py));
        Ok(state)
    }

    fn apply_host_state(
        &mut self,
        action: &Bound<'_, PyAny>,
        previous: &Bound<'_, PyAny>,
    ) -> PyResult<(Py<PyAny>, WorkbookActionImpact)> {
        let py = action.py();
        if self.can_reuse(action, previous)? {
            return Ok((previous.clone().unbind(), WorkbookActionImpact::default()));
        }
        let action = transport::from_compatible_document(action)?;
        self.host_snapshot = None;
        let impact = self
            .core
            .apply_value_with_impact(action)
            .map_err(value_error)?;
        Ok((self.make_host_snapshot(py)?, impact))
    }
}

#[pymethods]
impl CarbonPlotWorkbook {
    #[staticmethod]
    fn _graphcalc_links<'py>(
        py: Python<'py>,
        workbook_id: &Bound<'py, PyAny>,
        sheet_id: &Bound<'py, PyAny>,
        definitions: &Bound<'py, PyAny>,
        analysis: &Bound<'py, PyDict>,
        normalization: &Bound<'py, PyAny>,
        links: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, pyo3::types::PyList>> {
        graphcalc::links(
            py,
            workbook_id,
            sheet_id,
            definitions,
            analysis,
            normalization,
            links,
        )
    }

    #[staticmethod]
    fn _graphcalc_sheet_plan(
        binding: &Bound<'_, PyDict>,
        sheet_cells: &Bound<'_, PyDict>,
        changes: &Bound<'_, PyAny>,
    ) -> PyResult<Option<Vec<String>>> {
        graphcalc::sheet_plan(binding, sheet_cells, changes)
    }

    #[staticmethod]
    fn _merge_preferences(
        py: Python<'_>,
        saved: &Bound<'_, PyDict>,
        edits: &Bound<'_, PyDict>,
    ) -> PyResult<Py<PyAny>> {
        let saved = preference_fields(saved)?;
        let edits = preference_fields(edits)?;
        transport::to_python(py, &merge_workbook_preferences(&saved, &edits))
    }
    pub fn sheet_tab_menu(&self, id: &str, language: &str) -> Vec<(String, String, bool)> {
        let labels = match language {
            "TR" => ["Yeniden Adlandır", "Kapat"],
            "DE" => ["Umbenennen", "Schließen"],
            _ => ["Rename", "Close"],
        };
        self.core
            .sheet_tab_commands(id)
            .into_iter()
            .enumerate()
            .map(|(i, (command, enabled))| (command, labels[i].into(), enabled))
            .collect()
    }
    #[pyo3(signature=(existing, loaded=None))]
    fn _sheet_tab_plan(
        &self,
        py: Python<'_>,
        existing: Vec<(String, String)>,
        loaded: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<(
        Vec<(String, String, bool)>,
        Option<usize>,
        bool,
        Vec<String>,
    )> {
        let plan = self.core.tab_plan(&existing);
        let mut tabs = Vec::with_capacity(plan.tabs.len());
        if let Some(loaded) = loaded {
            let snapshot = match &self.host_snapshot {
                Some(state) => state.clone_ref(py),
                None => transport::to_python(py, &self.core.snapshot_value())?,
            };
            let sheets = snapshot.bind(py).get_item("document")?.get_item("sheets")?;
            for (index, (id, name)) in plan.tabs.into_iter().enumerate() {
                let restore = if existing.iter().any(|(old, _)| old == &id) {
                    match loaded.get_item(&id)? {
                        Some(old) => !old.eq(sheets.get_item(index)?)?,
                        None => true,
                    }
                } else {
                    true
                };
                tabs.push((id, name, restore));
            }
        } else {
            tabs.extend(plan.tabs.into_iter().map(|(id, name)| (id, name, false)));
        }
        Ok((tabs, plan.active, plan.rebuild, plan.removed))
    }
    pub fn range_highlights_json(&self, request_json: &str) -> PyResult<String> {
        self.core
            .range_highlights_json(request_json)
            .map_err(value_error)
    }
    pub fn range_highlight_plan(
        &self,
        request: &Bound<'_, PyAny>,
        language: &str,
    ) -> PyResult<Py<PyAny>> {
        let markers = self
            .core
            .range_highlight_plan(transport::from_compatible_document(request)?, language)
            .map_err(value_error)?;
        transport::to_python(request.py(), &markers)
    }
    fn _range_highlight_groups(
        &self,
        request: &Bound<'_, PyAny>,
        language: &str,
    ) -> PyResult<Py<PyAny>> {
        let groups = self
            .core
            .range_highlight_groups(transport::from_compatible_document(request)?, language)
            .map_err(value_error)?;
        transport::to_python(request.py(), &groups)
    }
    #[staticmethod]
    fn _visible_range_endpoints(
        bounds: Vec<[i32; 4]>,
        rows: Vec<i32>,
        columns: Vec<i32>,
        dimensions: [i32; 2],
    ) -> Vec<Option<[[i32; 2]; 2]>> {
        carbonplot_core::workbook::visible_range_endpoints(&bounds, &rows, &columns, dimensions)
    }
    #[staticmethod]
    fn _ranges_at_cell(bounds: Vec<[i32; 4]>, row: i32, column: i32) -> Vec<usize> {
        carbonplot_core::workbook::ranges_at_cell(&bounds, row, column)
    }
    #[staticmethod]
    fn _series_pick_bounds(
        ranges: Vec<[i32; 4]>,
        single_cell: bool,
        language: &str,
    ) -> (Option<[i32; 4]>, bool, &'static str) {
        carbonplot_core::workbook::series_pick_bounds(&ranges, single_cell, language)
    }
    #[staticmethod]
    fn _matrix_pick_bounds(ranges: Vec<[i32; 4]>) -> Option<[i32; 4]> {
        carbonplot_core::workbook::matrix_pick_bounds(&ranges)
    }
    #[staticmethod]
    fn _series_submission(request: &Bound<'_, PyAny>, language: &str) -> PyResult<Py<PyAny>> {
        let plan = carbonplot_core::workbook::series_submission(
            transport::from_compatible_document(request)?,
            language,
        )
        .map_err(value_error)?;
        transport::to_python(request.py(), &plan)
    }
    #[staticmethod]
    #[pyo3(signature=(disabled, y2, previous, new))]
    fn _series_membership_after_commit(
        disabled: std::collections::BTreeSet<String>,
        y2: std::collections::BTreeSet<String>,
        previous: Option<&str>,
        new: &str,
    ) -> (
        std::collections::BTreeSet<String>,
        std::collections::BTreeSet<String>,
    ) {
        carbonplot_core::workbook::series_membership_after_commit(disabled, y2, previous, new)
    }
    #[staticmethod]
    fn _edit_series_membership(
        disabled: std::collections::BTreeSet<String>,
        y2: std::collections::BTreeSet<String>,
        action: &Bound<'_, PyAny>,
    ) -> PyResult<(
        std::collections::BTreeSet<String>,
        std::collections::BTreeSet<String>,
    )> {
        carbonplot_core::workbook::edit_series_membership(
            disabled,
            y2,
            transport::from_compatible_document(action)?,
        )
        .map_err(value_error)
    }
    #[staticmethod]
    fn _analysis_status(
        request: &Bound<'_, PyAny>,
        language: &str,
    ) -> PyResult<(String, String, bool)> {
        carbonplot_core::workbook::analysis_status(
            transport::from_compatible_document(request)?,
            language,
        )
        .map_err(value_error)
    }
    #[staticmethod]
    pub fn range_address(bounds: [usize; 4]) -> String {
        carbonplot_core::workbook::range_address(bounds)
    }
    #[new]
    pub fn new() -> Self {
        Self {
            core: carbonplot_core::workbook::WorkbookCore::new(),
            host_snapshot: None,
        }
    }
    pub fn snapshot_state(&mut self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        self.host_snapshot = None;
        self.make_host_snapshot(py)
    }
    pub fn apply_state(
        &mut self,
        action: &Bound<'_, PyAny>,
        previous: &Bound<'_, PyAny>,
    ) -> PyResult<Py<PyAny>> {
        Ok(self.apply_host_state(action, previous)?.0)
    }
    fn _apply_state_with_impact(
        &mut self,
        action: &Bound<'_, PyAny>,
        previous: &Bound<'_, PyAny>,
    ) -> PyResult<(Py<PyAny>, bool, Option<String>, Option<bool>)> {
        let (state, impact) = self.apply_host_state(action, previous)?;
        Ok((
            state,
            impact.invalidate_plots,
            impact.linked_sheet,
            impact.spreadsheet_changed,
        ))
    }
    fn _apply_spreadsheet_batch(
        &mut self,
        actions: &Bound<'_, PyAny>,
    ) -> PyResult<(Py<PyAny>, Vec<String>)> {
        let changed = self
            .core
            .apply_spreadsheet_batch(transport::from_compatible_document(actions)?)
            .map_err(value_error)?;
        Ok((self.make_host_snapshot(actions.py())?, changed))
    }
    pub fn restore_state(&mut self, document: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let document_value = transport::from_compatible_document(document)?;
        self.host_snapshot = None;
        self.core
            .restore_value(document_value)
            .map_err(value_error)?;
        self.make_host_snapshot(document.py())
    }
    pub fn snapshot_json(&mut self) -> PyResult<String> {
        self.host_snapshot = None;
        self.core.snapshot_json().map_err(value_error)
    }
    pub fn apply_json(&mut self, action_json: &str) -> PyResult<String> {
        self.host_snapshot = None;
        self.core.apply_json(action_json).map_err(value_error)
    }
    pub fn restore_json(&mut self, document_json: &str) -> PyResult<String> {
        self.host_snapshot = None;
        self.core.restore_json(document_json).map_err(value_error)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.host_snapshot)
    }

    fn __clear__(&mut self) {
        self.host_snapshot = None;
    }
}
