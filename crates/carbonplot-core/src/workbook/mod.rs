//! Multi-sheet workbook state, spreadsheet batch edits, and range bindings.
//!
//! Provides [`WorkbookCore`] for sheet lifecycle, undo/redo history, range highlights, tab planning, and series membership updates.
type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
include!("model.rs");
include!("ranges.rs");
mod graphcalc;
mod series;
mod status;
pub use graphcalc::{graphcalc_column_labels, graphcalc_required_sheets};
pub use series::{edit_series_membership, series_membership_after_commit, series_submission};
pub use status::analysis_status;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_workbook.rs:311-314
// Source file SHA-256: 5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6

pub struct WorkbookCore {
    document: Document,
}

#[derive(Default)]
pub struct WorkbookActionImpact {
    pub invalidate_plots: bool,
    pub linked_sheet: Option<String>,
    pub spreadsheet_changed: Option<bool>,
}

pub struct WorkbookTabPlan {
    pub tabs: Vec<(String, String)>,
    pub active: Option<usize>,
    pub rebuild: bool,
    pub removed: Vec<String>,
}

impl WorkbookCore {
    pub fn tab_plan(&self, existing: &[(String, String)]) -> WorkbookTabPlan {
        let tabs: Vec<_> = self
            .document
            .sheets
            .iter()
            .map(|sheet| (sheet.id.clone(), sheet.name.clone()))
            .collect();
        let active = tabs.iter().position(|(id, _)| id == &self.document.active);
        let removed = existing
            .iter()
            .filter(|(id, _)| !tabs.iter().any(|(wanted, _)| wanted == id))
            .map(|(id, _)| id.clone())
            .collect();
        let rebuild = existing != tabs;
        WorkbookTabPlan {
            tabs,
            active,
            rebuild,
            removed,
        }
    }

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

    pub fn range_highlight_plan(
        &self,
        request: serde_json::Value,
        language: &str,
    ) -> Result<serde_json::Value> {
        serde_json::to_value(self.presented_ranges(request, language)?).map_err(message)
    }

    fn presented_ranges(
        &self,
        request: serde_json::Value,
        language: &str,
    ) -> Result<Vec<RangePresentation>> {
        let request = serde_json::from_value(request).map_err(message)?;
        Ok(self
            .document
            .range_markers(request)
            .into_iter()
            .map(|marker| marker.present(language))
            .collect())
    }

    pub fn range_highlight_groups(
        &self,
        request: serde_json::Value,
        language: &str,
    ) -> Result<serde_json::Value> {
        let markers = self.presented_ranges(request, language)?;
        let mut by_sheet = BTreeMap::<&str, Vec<&RangePresentation>>::new();
        for marker in &markers {
            by_sheet
                .entry(&marker.marker.sheet_id)
                .or_default()
                .push(marker);
        }
        Ok(serde_json::json!({
            "active": self.document.active,
            "markers": markers,
            "by_sheet": by_sheet,
        }))
    }

    pub fn new() -> Self {
        Self {
            document: Document::default(),
        }
    }

    pub fn snapshot_json(&self) -> Result<String> {
        serde_json::to_string(&self.snapshot_value()).map_err(|error| message(error.to_string()))
    }

    pub fn active_sheet(&self) -> &str {
        &self.document.active
    }

    pub fn snapshot_value(&self) -> serde_json::Value {
        let active = self
            .document
            .sheets
            .iter()
            .find(|sheet| sheet.id == self.document.active);
        serde_json::json!({
            "document": self.document,
            "can_undo": active.is_some_and(|sheet| !sheet.undo.is_empty()),
            "can_redo": active.is_some_and(|sheet| !sheet.redo.is_empty()),
        })
    }

    pub fn apply_json(&mut self, action_json: &str) -> Result<String> {
        let action =
            serde_json::from_str(action_json).map_err(|error| message(error.to_string()))?;
        self.document.apply(action).map_err(message)?;
        self.snapshot_json()
    }

    pub fn apply_value(&mut self, action: serde_json::Value) -> Result<()> {
        self.apply_value_with_impact(action).map(|_| ())
    }

    pub fn apply_value_with_impact(
        &mut self,
        action: serde_json::Value,
    ) -> Result<WorkbookActionImpact> {
        let action = serde_json::from_value(action).map_err(message)?;
        self.document.apply(action).map_err(message)
    }

    pub fn apply_spreadsheet_batch(&mut self, actions: serde_json::Value) -> Result<Vec<String>> {
        let actions: Vec<Action> = serde_json::from_value(actions).map_err(message)?;
        let edits = actions
            .into_iter()
            .map(|action| match action {
                Action::Spreadsheet(edit) => self.document.prepare_spreadsheet(edit),
                _ => Err("Expected a spreadsheet edit.".into()),
            })
            .collect::<Result<Vec<_>>>()?;
        let mut changed = Vec::new();
        let mut seen = HashSet::new();
        for (index, edit) in edits {
            let sheet = &mut self.document.sheets[index];
            if edit.apply(sheet) && seen.insert(index) {
                changed.push(sheet.id.clone());
            }
        }
        Ok(changed)
    }

    pub fn restore_json(&mut self, document_json: &str) -> Result<String> {
        let document: Document =
            serde_json::from_str(document_json).map_err(|error| message(error.to_string()))?;
        self.restore_document(document)?;
        self.snapshot_json()
    }

    pub fn restore_value(&mut self, document: serde_json::Value) -> Result<()> {
        self.restore_document(serde_json::from_value(document).map_err(message)?)
    }

    fn restore_document(&mut self, document: Document) -> Result<()> {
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
        Ok(())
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
    fn worksheet_selection_distinguishes_series_names_ranges_and_matrices() {
        let cell = [1, 1, 1, 1];
        let row = [1, 1, 1, 3];
        let block = [1, 1, 2, 3];
        assert_eq!(series_pick_bounds(&[], false, "EN"), (None, true, ""));
        assert_eq!(
            series_pick_bounds(&[row], false, "EN"),
            (Some(row), false, "")
        );
        assert_eq!(
            series_pick_bounds(&[row], true, "EN"),
            (None, false, "Select one cell for the series name.")
        );
        assert_eq!(
            series_pick_bounds(&[block], true, "TR"),
            (None, true, "Tek bir satır veya sütun seçin.")
        );
        assert_eq!(
            series_pick_bounds(&[cell, row], false, "TR"),
            (None, true, "Tek bir satır veya sütun seçin.")
        );
        assert_eq!(matrix_pick_bounds(&[block, row]), Some(block));
        assert_eq!(matrix_pick_bounds(&[row, block]), None);
    }

    #[test]
    fn range_endpoints_follow_visible_order_and_skip_hidden_or_out_of_bounds_sections() {
        let bounds = [[4, 1, 12, 6], [7, 2, 7, 2], [4, 0, 20, 6], [6, 3, 6, 3]];
        let endpoints = visible_range_endpoints(&bounds, &[12, 8, 4, 6], &[6, 3, 1], [20, 10]);
        assert_eq!(
            endpoints,
            vec![Some([[12, 6], [6, 1]]), None, None, Some([[6, 3], [6, 3]])]
        );
        assert_eq!(ranges_at_cell(&bounds, 6, 3), vec![0, 2, 3]);
    }

    #[test]
    fn grouped_ranges_preserve_global_and_per_sheet_marker_order() {
        use serde_json::json;

        let mut workbook = WorkbookCore::new();
        for name in ["Source", "Reference"] {
            workbook
                .apply_value(json!({"action": "add", "name": name}))
                .unwrap();
        }
        let state = workbook.snapshot_value();
        let first = &state["document"]["sheets"][0]["id"];
        let second = &state["document"]["sheets"][1]["id"];
        let request = json!({"series": [
            {"name": "Pair", "x_range": [0, 0, 2, 0], "x_sheet": first,
             "y_range": [0, 1, 2, 1], "y_sheet": second},
            {"name": "Reference", "x_range": [0, 1, 2, 1], "x_sheet": second}
        ]});
        let plan = workbook
            .range_highlight_groups(request.clone(), "TR")
            .unwrap();
        assert_eq!(
            plan["markers"],
            workbook.range_highlight_plan(request, "TR").unwrap()
        );
        let markers = plan["markers"].as_array().unwrap();
        assert_eq!(plan["active"], *second);
        assert_eq!(
            plan["by_sheet"][first.as_str().unwrap()],
            json!([markers[0]])
        );
        assert_eq!(
            plan["by_sheet"][second.as_str().unwrap()],
            json!([markers[1], markers[2]])
        );
    }

    #[test]
    fn tab_plan_preserves_active_identity_and_removes_only_obsolete_tabs() {
        use serde_json::json;

        let mut workbook = WorkbookCore::new();
        for name in ["First", "Second"] {
            workbook
                .apply_value(json!({"action": "add", "name": name}))
                .unwrap();
        }
        let initial = workbook.tab_plan(&[]);
        assert_eq!(initial.active, Some(1));
        assert!(initial.rebuild);
        assert!(!workbook.tab_plan(&initial.tabs).rebuild);

        let first = &initial.tabs[0].0;
        let second = &initial.tabs[1].0;
        workbook
            .apply_value(json!({"action": "rename", "id": first, "name": "Renamed"}))
            .unwrap();
        let renamed = workbook.tab_plan(&initial.tabs);
        assert!(renamed.rebuild);
        assert_eq!(renamed.active, Some(1));
        assert!(renamed.removed.is_empty());
        assert_eq!(renamed.tabs[0], (first.clone(), "Renamed".into()));

        workbook
            .apply_value(json!({"action": "remove", "id": second}))
            .unwrap();
        let removed = workbook.tab_plan(&renamed.tabs);
        assert_eq!(removed.active, Some(0));
        assert_eq!(removed.removed, vec![second.clone()]);
    }

    #[test]
    fn spreadsheet_batch_rejects_invalid_edits_without_committing_valid_sheets() {
        use serde_json::json;

        let mut workbook = WorkbookCore::new();
        for name in ["First", "Second"] {
            workbook
                .apply_value(json!({"action": "add", "name": name, "cells": [["original"]]}))
                .unwrap();
        }
        let before = workbook.snapshot_value();
        let first = &before["document"]["sheets"][0]["id"];
        let second = &before["document"]["sheets"][1]["id"];
        let mut edits = json!([
            {"action": "spreadsheet", "id": first, "cells": [["changed"]],
             "state": {"bold": true}, "rows": 30, "columns": 12},
            {"action": "spreadsheet", "id": second, "cells": [["original"]],
             "state": {"bold": true}, "rows": 0, "columns": 12},
        ]);
        assert!(workbook.apply_spreadsheet_batch(edits.clone()).is_err());
        assert_eq!(workbook.snapshot_value(), before);
        workbook
            .apply_value(json!({"action": "select", "id": first}))
            .unwrap();
        assert_eq!(workbook.snapshot_value()["can_undo"], false);

        edits[1]["rows"] = json!(30);
        assert_eq!(
            workbook.apply_spreadsheet_batch(edits).unwrap(),
            vec![first.as_str().unwrap()]
        );
        assert_eq!(workbook.snapshot_value()["can_undo"], true);
        workbook.apply_value(json!({"action": "undo"})).unwrap();
        assert_eq!(
            workbook.snapshot_value()["document"]["sheets"][0]["cells"],
            json!([["original"]])
        );
        assert_eq!(
            workbook.snapshot_value()["document"]["sheets"][1]["datasheet_state"],
            json!({"bold": true})
        );
    }

    #[test]
    fn workbook_impact_distinguishes_spreadsheet_data_and_format_edits() {
        let mut workbook = WorkbookCore::new();
        workbook
            .apply_value(serde_json::json!({"action": "add", "name": "Data"}))
            .unwrap();
        let sheet = workbook.active_sheet().to_owned();
        let mut action = serde_json::json!({
            "action": "spreadsheet", "id": sheet, "cells": [["=1+1", ""]],
            "state": {"bold": false}, "rows": 30, "columns": 12,
        });
        let impact = workbook.apply_value_with_impact(action.clone()).unwrap();
        assert_eq!(impact.spreadsheet_changed, Some(true));
        assert!(!impact.invalidate_plots);
        assert!(impact.linked_sheet.is_none());

        action["state"]["bold"] = serde_json::Value::Bool(true);
        action["column_widths"] = serde_json::json!([[0, 190]]);
        let impact = workbook.apply_value_with_impact(action).unwrap();
        assert_eq!(impact.spreadsheet_changed, Some(false));
        assert_eq!(
            workbook.snapshot_value()["document"]["sheets"][0]["cells"],
            serde_json::json!([["=1+1"]])
        );
        assert_eq!(
            workbook.snapshot_value()["document"]["sheets"][0]["column_widths"]["0"],
            190
        );
    }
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
