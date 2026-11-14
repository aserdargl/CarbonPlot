type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
include!("model.rs");
include!("ranges.rs");
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:311-314
// Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6

pub struct WorkbookCore {
    document: Document,
}
impl WorkbookCore {
    pub fn sheet_tab_commands(&self, id: &str) -> Vec<(String, bool)> {
        if !self.document.sheets.iter().any(|s| s.id == id) {
            return vec![];
        }
        vec![
            ("rename".into(), true),
            ("close".into(), self.document.sheets.len() > 1),
        ]
    }
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:453-507
    // Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6
    pub fn range_highlights_json(&self, request_json: &str) -> Result<String> {
        let request =
            serde_json::from_str(request_json).map_err(|error| message(error.to_string()))?;
        serde_json::to_string(&self.document.range_markers(request))
            .map_err(|error| message(error.to_string()))
    }

    pub fn new() -> Self {
        Self {
            document: Document::default(),
        }
    }

    pub fn snapshot_json(&self) -> Result<String> {
        let active = self
            .document
            .sheets
            .iter()
            .find(|sheet| sheet.id == self.document.active);
        serde_json::to_string(&serde_json::json!({
            "document": self.document,
            "can_undo": active.is_some_and(|sheet| !sheet.undo.is_empty()),
            "can_redo": active.is_some_and(|sheet| !sheet.redo.is_empty()),
        }))
        .map_err(|error| message(error.to_string()))
    }

    pub fn apply_json(&mut self, action_json: &str) -> Result<String> {
        let action =
            serde_json::from_str(action_json).map_err(|error| message(error.to_string()))?;
        self.document.apply(action).map_err(message)?;
        self.snapshot_json()
    }

    pub fn restore_json(&mut self, document_json: &str) -> Result<String> {
        let document: Document =
            serde_json::from_str(document_json).map_err(|error| message(error.to_string()))?;
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        if document.sheets.is_empty()
            || !document.sheets.iter().any(|s| s.id == document.active)
            || document.sheets.iter().any(|s| {
                !ids.insert(&s.id)
                    || !names.insert(s.name.to_lowercase())
                    || !valid_name(&s.name)
                    || s.rows < s.cells.len()
                    || s.columns < s.cells.iter().map(Vec::len).max().unwrap_or(0)
            })
        {
            return Err(message("Invalid worksheet document."));
        }
        self.document = document;
        self.snapshot_json()
    }
}

impl Default for WorkbookCore {
    fn default() -> Self {
        Self::new()
    }
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:509-648
// Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tab_commands_target_identity_and_preserve_a_surviving_active_sheet() {
        let mut workbook = WorkbookCore::new();
        workbook
            .document
            .apply(Action::Add {
                name: "First".into(),
                cells: vec![vec!["1".into()]],
            })
            .unwrap();
        let first = workbook.document.active.clone();
        let menu = workbook.sheet_tab_commands(&first);
        assert_eq!(menu[0], ("rename".into(), true));
        assert_eq!(menu[1], ("close".into(), false));
        workbook
            .document
            .apply(Action::Add {
                name: "Second".into(),
                cells: vec![vec!["2".into()]],
            })
            .unwrap();
        let second = workbook.document.active.clone();
        assert_eq!(
            workbook.sheet_tab_commands(&first)[1],
            ("close".into(), true)
        );
        workbook
            .document
            .apply(Action::Rename {
                name: "Renamed".into(),
                id: Some(first.clone()),
            })
            .unwrap();
        assert_eq!(workbook.document.active, second);
        assert_eq!(workbook.document.sheets[0].name, "Renamed");
        assert!(workbook
            .document
            .apply(Action::Rename {
                name: "Second".into(),
                id: Some(first.clone())
            })
            .is_err());
        assert!(workbook
            .document
            .apply(Action::Rename {
                name: "Missing".into(),
                id: Some("missing".into())
            })
            .is_err());
        assert!(workbook.sheet_tab_commands("missing").is_empty());
        workbook
            .document
            .apply(Action::Remove { id: first.clone() })
            .unwrap();
        assert_eq!(workbook.document.active, second);
        assert!(workbook
            .document
            .apply(Action::Remove { id: second.clone() })
            .is_err());
        let saved = serde_json::to_value(&workbook.document).unwrap();
        assert_eq!(saved["sheets"][0]["cells"][0][0], "2");
        assert_eq!(saved["sheets"][0]["id"], second);
        assert!(workbook.sheet_tab_commands(&first).is_empty());
    }

    #[test]
    fn sheets_keep_values_names_history_and_sizes_independent() {
        let mut doc = Document::default();
        doc.apply(Action::Add {
            name: "Data".into(),
            cells: vec![vec!["1".into()]],
        })
        .unwrap();
        let first = doc.active.clone();
        doc.apply(Action::Replace {
            cells: vec![vec!["2".into()]],
        })
        .unwrap();
        doc.apply(Action::Undo).unwrap();
        assert_eq!(doc.active_mut().unwrap().cells[0][0], "1");
        doc.apply(Action::Redo).unwrap();
        assert_eq!(doc.active_mut().unwrap().cells[0][0], "2");
        doc.apply(Action::Add {
            name: "Data".into(),
            cells: vec![],
        })
        .unwrap();
        assert_eq!(doc.active_mut().unwrap().name, "Data (2)");
        assert!(doc
            .apply(Action::Rename {
                name: "Data".into(),
                id: None,
            })
            .is_err());
        assert!(doc
            .apply(Action::Rename {
                name: "Bad/Name".into(),
                id: None,
            })
            .is_err());
        doc.apply(Action::Select { id: first }).unwrap();
        doc.apply(Action::Dimensions {
            columns: vec![(0, 155)],
            rows: vec![(0, 35)],
            row_count: 30,
        })
        .unwrap();
        doc.apply(Action::Grow {
            rows: 31,
            columns: 12,
        })
        .unwrap();
        let sheet = doc.active_mut().unwrap();
        assert_eq!(sheet.column_widths[&0], 155);
        assert!(sheet.row_heights.is_empty());
        let roundtrip: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(roundtrip.sheets[0].cells[0][0], "2");
    }
    #[test]
    fn dimensions_json_accepts_numeric_indices_without_map_key_coercion() {
        let mut doc = Document::default();
        doc.apply(Action::Add {
            name: "Sheet".into(),
            cells: vec![],
        })
        .unwrap();
        let action = serde_json::from_str(
            r#"{"action":"dimensions","columns":[[0,155]],"rows":[[1,35]],"row_count":30}"#,
        )
        .unwrap();
        doc.apply(action).unwrap();
        let sheet = doc.active_mut().unwrap();
        assert_eq!(sheet.column_widths[&0], 155);
        assert_eq!(sheet.row_heights[&1], 35);
    }
}
