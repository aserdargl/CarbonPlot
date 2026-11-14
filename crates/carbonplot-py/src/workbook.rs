use crate::value_error;
use pyo3::prelude::*;
#[pyclass]
pub struct CarbonPlotWorkbook {
    core: carbonplot_core::workbook::WorkbookCore,
}
#[pymethods]
impl CarbonPlotWorkbook {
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
    pub fn range_highlights_json(&self, request_json: &str) -> PyResult<String> {
        self.core
            .range_highlights_json(request_json)
            .map_err(value_error)
    }
    #[new]
    pub fn new() -> Self {
        Self {
            core: carbonplot_core::workbook::WorkbookCore::new(),
        }
    }
    pub fn snapshot_json(&self) -> PyResult<String> {
        self.core.snapshot_json().map_err(value_error)
    }
    pub fn apply_json(&mut self, action_json: &str) -> PyResult<String> {
        self.core.apply_json(action_json).map_err(value_error)
    }
    pub fn restore_json(&mut self, document_json: &str) -> PyResult<String> {
        self.core.restore_json(document_json).map_err(value_error)
    }
}
