//! Multi-panel layout state, retained plot geometry, and linked workbook axis pools.
//!
//! Manages panel grids, series assignment, workspace snapshots, point buffers, and panel export plans via [`LayoutCore`].
type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
use crate::presentation::presentation_profile;
use std::collections::HashMap;
include!("model.rs");
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:895-915
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
fn workspace_snapshot(recipe: &Recipe, analysis: Value) -> std::result::Result<Value, String> {
    recipe.validate()?;
    if analysis.get("ok").and_then(Value::as_bool) != Some(true)
        || analysis["kpi"]["point_count"].as_u64().unwrap_or(0) == 0
    {
        return Err("The selected plot has no data.".into());
    }
    let title = analysis["suggested_title"].as_str().unwrap_or("").trim();
    let name = if title.is_empty() {
        "CarbonPlot".to_string()
    } else {
        format!("CarbonPlot · {title}")
    };
    // Keep the complete computed payload: normalized values, disabled series,
    // categories and precomputed curves must survive without recalculation.
    Ok(serde_json::json!({
        "version": 1, "name": name, "analysis": analysis,
        "recipe": recipe,
    }))
}

pub struct LayoutCore {
    document: Document,
    main_request: Option<Value>,
    main_result: Option<Value>,
    main_paths: crate::main_plot::MainPaths,
    main_tile_indices: Vec<Option<crate::paint::PathTileIndex>>,
    main_pick_index: Option<crate::picking::PickIndex>,
    main_ordered_line: bool,
    main_xyz: Option<Vec<points::XyzSamples>>,
    main_generation: u64,
    navigation_keys: Option<policy::NavigationKeys>,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum PanelAction {
    SaveActive { recipe: Box<Recipe> },
    Restore { document: Document },
    SetRows { value: usize },
    SetColumns { value: usize },
    SetEnabled { value: bool },
    AddPanel,
    SelectPanel { id: String },
    RemovePanel { id: String },
    SwapPanels { source: String, target: String },
    AssignSeries { request: Value },
    ArrangeSeries { request: Value },
    WorkbookAxisPools { request: WorkbookAxisAction },
}

#[derive(Serialize)]
struct WorkbookSeriesChange {
    state: Value,
    invalidated: Vec<String>,
    changed: bool,
}

impl LayoutCore {
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1652-1812
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35

    pub fn new() -> Self {
        Self {
            document: Document::default(),
            main_request: None,
            main_result: None,
            main_paths: Vec::new(),
            main_tile_indices: Vec::new(),
            main_pick_index: None,
            main_ordered_line: false,
            main_xyz: None,
            main_generation: 0,
            navigation_keys: None,
        }
    }

    pub fn panel_limit(&self) -> usize {
        PANEL_LIMIT
    }

    pub fn grid_shape(&self) -> (usize, usize) {
        self.document.grid_shape()
    }

    pub fn placements(&self) -> Vec<(String, usize, usize)> {
        let columns = self.document.grid_shape().1;
        self.document
            .panels
            .iter()
            .enumerate()
            .map(|(index, panel)| (panel.id.clone(), index / columns, index % columns))
            .collect()
    }

    pub fn set_grid(&mut self, rows: usize, columns: usize) -> Result<String> {
        self.document.set_grid(rows, columns).map_err(message)?;
        self.snapshot_json()
    }

    pub fn set_rows(&mut self, rows: usize) -> Result<String> {
        self.set_panel_rows(rows)?;
        self.snapshot_json()
    }

    fn set_panel_rows(&mut self, rows: usize) -> Result<()> {
        if !(1..=PANEL_LIMIT).contains(&rows) {
            return Err(message("Use 1–8 rows."));
        }
        let columns = self
            .document
            .grid_shape()
            .1
            .max(self.document.panels.len().div_ceil(rows));
        self.document.set_grid(rows, columns).map_err(message)
    }

    pub fn set_columns(&mut self, columns: usize) -> Result<String> {
        self.set_panel_columns(columns)?;
        self.snapshot_json()
    }

    fn set_panel_columns(&mut self, columns: usize) -> Result<()> {
        if !(1..=PANEL_LIMIT).contains(&columns) {
            return Err(message("Use 1–8 columns."));
        }
        let rows = self
            .document
            .grid_shape()
            .0
            .max(self.document.panels.len().div_ceil(columns));
        self.document.set_grid(rows, columns).map_err(message)
    }

    pub fn snapshot_json(&self) -> Result<String> {
        serde_json::to_string(&self.document).map_err(|e| message(e.to_string()))
    }

    pub fn panel_state(&self) -> Result<Value> {
        serde_json::to_value(&self.document).map_err(message)
    }

    pub fn workbook_panel_refresh_plan(
        &self,
        epoch: u64,
        analyzed: &HashMap<String, u64>,
        rendered: &HashMap<String, (u64, String)>,
    ) -> Result<Vec<(String, Option<String>)>> {
        let mut pending = Vec::new();
        if !self.document.enabled {
            return Ok(pending);
        }
        for panel in &self.document.panels {
            if panel.id == self.document.active {
                continue;
            }
            let mut recipe = serde_json::to_value(&panel.recipe).map_err(message)?;
            recipe.sort_all_objects();
            let signature = recipe.to_string();
            let needs_render = rendered
                .get(&panel.id)
                .is_none_or(|(generation, previous)| {
                    *generation != epoch || previous != &signature
                });
            if needs_render || analyzed.get(&panel.id) != Some(&epoch) {
                pending.push((panel.id.clone(), needs_render.then_some(signature)));
            }
        }
        Ok(pending)
    }

    pub fn panel_action(&mut self, request: Value) -> Result<Value> {
        match serde_json::from_value(request).map_err(message)? {
            PanelAction::SaveActive { recipe } => self.save_panel_recipe(*recipe)?,
            PanelAction::Restore { document } => self.restore_document(document)?,
            PanelAction::SetRows { value } => self.set_panel_rows(value)?,
            PanelAction::SetColumns { value } => self.set_panel_columns(value)?,
            PanelAction::SetEnabled { value } => self.enable_panels(value)?,
            PanelAction::AddPanel => {
                self.document.add().map_err(message)?;
            }
            PanelAction::SelectPanel { id } => self.select_active_panel(&id)?,
            PanelAction::RemovePanel { id } => self.remove_panel_and_axes(&id)?,
            PanelAction::SwapPanels { source, target } => {
                self.document
                    .swap_panels(&source, &target)
                    .map_err(message)?;
            }
            PanelAction::AssignSeries { request } => {
                return Ok(self.assign_panel_series(&request)?.state);
            }
            PanelAction::ArrangeSeries { request } => {
                return Ok(self.arrange_panel_series(&request)?.state);
            }
            PanelAction::WorkbookAxisPools { request } => {
                if let Some(resolved) = self.apply_axis_pools(request)? {
                    return Ok(resolved);
                }
            }
        }
        self.panel_state()
    }

    pub fn matrix_axis_json(
        &self,
        labels: Vec<String>,
        cell_edges: bool,
        manual: Option<[f64; 2]>,
    ) -> String {
        crate::matrix_axis::plan(&labels, cell_edges, manual).to_string()
    }

    pub fn workspace_snapshot_json(&self, analysis_json: &str) -> Result<String> {
        let analysis = serde_json::from_str(analysis_json).map_err(|e| message(e.to_string()))?;
        let recipe = &self.document.panels[self.document.active_index()].recipe;
        let snapshot = workspace_snapshot(recipe, analysis).map_err(message)?;
        serde_json::to_string(&snapshot).map_err(|e| message(e.to_string()))
    }

    pub fn save_active_json(&mut self, recipe_json: &str) -> Result<String> {
        let recipe: Recipe =
            serde_json::from_str(recipe_json).map_err(|e| message(e.to_string()))?;
        self.save_panel_recipe(recipe)?;
        self.snapshot_json()
    }

    fn save_panel_recipe(&mut self, recipe: Recipe) -> Result<()> {
        recipe.validate().map_err(message)?;
        let index = self.document.active_index();
        self.document.panels[index].recipe = recipe;
        Ok(())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<String> {
        self.enable_panels(enabled)?;
        self.snapshot_json()
    }

    fn enable_panels(&mut self, enabled: bool) -> Result<()> {
        if enabled && self.document.panels.len() == 1 {
            let active = self.document.active.clone();
            self.document.add().map_err(message)?;
            self.document.active = active;
        }
        self.document.enabled = enabled;
        Ok(())
    }

    pub fn add_panel(&mut self) -> Result<String> {
        self.document.add().map_err(message)?;
        self.snapshot_json()
    }

    pub fn select_panel(&mut self, id: &str) -> Result<String> {
        self.select_active_panel(id)?;
        self.snapshot_json()
    }

    fn select_active_panel(&mut self, id: &str) -> Result<()> {
        if !self.document.panels.iter().any(|p| p.id == id) {
            return Err(message("Unknown plot."));
        }
        self.document.active = id.into();
        Ok(())
    }

    pub fn remove_panel(&mut self, id: &str) -> Result<String> {
        self.remove_panel_and_axes(id)?;
        self.snapshot_json()
    }

    fn remove_panel_and_axes(&mut self, id: &str) -> Result<()> {
        self.document.remove(id).map_err(message)?;
        self.document.axis_pools.detach(id);
        Ok(())
    }

    pub fn workbook_axis_pools_json(&mut self, request_json: &str) -> Result<String> {
        let action: WorkbookAxisAction = serde_json::from_str(request_json).map_err(message)?;
        match self.apply_axis_pools(action)? {
            Some(resolved) => serde_json::to_string(&resolved).map_err(message),
            None => self.snapshot_json(),
        }
    }

    fn apply_axis_pools(&mut self, action: WorkbookAxisAction) -> Result<Option<Value>> {
        match action {
            WorkbookAxisAction::Resolve { panels } => {
                Ok(Some(self.document.axis_pools.resolve(panels)))
            }
            action => {
                let mut pools = self.document.axis_pools.clone();
                pools.apply(action, &self.document.panels)?;
                self.document.axis_pools = pools;
                Ok(None)
            }
        }
    }

    pub fn swap_panels(&mut self, source: &str, target: &str) -> Result<String> {
        self.document.swap_panels(source, target).map_err(message)?;
        self.snapshot_json()
    }

    pub fn assign_series_json(&mut self, request_json: &str) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|error| message(error.to_string()))?;
        self.assign_panel_series(&request)?;
        self.snapshot_json()
    }

    pub fn workbook_series_change(&mut self, action: &str, request: Value) -> Result<Value> {
        let change = match action {
            "assign_series" => self.assign_panel_series(&request)?,
            "arrange_series" => self.arrange_panel_series(&request)?,
            _ => return Err("Invalid workbook series action.".into()),
        };
        serde_json::to_value(change).map_err(message)
    }

    fn assign_panel_series(&mut self, request: &Value) -> Result<WorkbookSeriesChange> {
        let mut candidate = self.document.clone();
        let invalidated = Vec::from(candidate.assign_series(request)?);
        let state = serde_json::to_value(&candidate).map_err(message)?;
        self.document = candidate;
        Ok(WorkbookSeriesChange {
            state,
            invalidated,
            changed: true,
        })
    }

    pub fn arrange_series_json(&mut self, request_json: &str) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|error| message(error.to_string()))?;
        self.arrange_panel_series(&request)?;
        self.snapshot_json()
    }

    fn arrange_panel_series(&mut self, request: &Value) -> Result<WorkbookSeriesChange> {
        let expected = self.panel_state()?;
        if request["expected"] != expected {
            return Err(message(if request["lang"] == "TR" {
                "Grafikler değişti; menüyü kapatıp yeniden açın."
            } else {
                "Plots changed; close and reopen the menu."
            }));
        }
        let mut candidate = self.document.clone();
        candidate.arrange_series(request).map_err(message)?;
        let state = serde_json::to_value(&candidate).map_err(message)?;
        let previous = expected["panels"].as_array().expect("serialized panels");
        let panels = state["panels"].as_array().expect("serialized panels");
        let invalidated = candidate
            .panels
            .iter()
            .zip(panels)
            .filter(|(_, panel)| !previous.contains(panel))
            .map(|(panel, _)| panel.id.clone())
            .collect();
        let changed = state != expected;
        self.document = candidate;
        Ok(WorkbookSeriesChange {
            state,
            invalidated,
            changed,
        })
    }

    pub fn restore_json(&mut self, document_json: &str) -> Result<String> {
        self.restore_panel_settings(document_json)?;
        self.snapshot_json()
    }

    pub fn restore_panel_settings(&mut self, document_json: &str) -> Result<()> {
        let document: Document =
            serde_json::from_str(document_json).map_err(|e| message(e.to_string()))?;
        self.restore_document(document)
    }

    fn restore_document(&mut self, document: Document) -> Result<()> {
        document.validate().map_err(message)?;
        document.axis_pools.validate(&document.panels)?;
        self.document = document;
        Ok(())
    }
}

impl Default for LayoutCore {
    fn default() -> Self {
        Self::new()
    }
}
mod line_source;
pub use line_source::LineSource;
pub mod points;
mod policy;
pub use policy::PanelExportPlan;
mod preferences;
pub use preferences::{merge_workbook_preferences, WORKBOOK_PREFERENCE_KEYS};
mod retained;
#[cfg(test)]
#[path = "tests.rs"]
mod source_tests;
mod style;
include!("workbook_axis_pools.rs");
