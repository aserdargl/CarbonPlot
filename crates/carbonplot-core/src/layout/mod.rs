type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
use crate::presentation::presentation_profile;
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
    main_generation: u64,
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
            main_generation: 0,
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
        if !(1..=PANEL_LIMIT).contains(&rows) {
            return Err(message("Use 1–8 rows."));
        }
        let columns = self
            .document
            .grid_shape()
            .1
            .max(self.document.panels.len().div_ceil(rows));
        self.set_grid(rows, columns)
    }

    pub fn set_columns(&mut self, columns: usize) -> Result<String> {
        if !(1..=PANEL_LIMIT).contains(&columns) {
            return Err(message("Use 1–8 columns."));
        }
        let rows = self
            .document
            .grid_shape()
            .0
            .max(self.document.panels.len().div_ceil(columns));
        self.set_grid(rows, columns)
    }

    pub fn snapshot_json(&self) -> Result<String> {
        serde_json::to_string(&self.document).map_err(|e| message(e.to_string()))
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
        recipe.validate().map_err(message)?;
        let index = self.document.active_index();
        self.document.panels[index].recipe = recipe;
        self.snapshot_json()
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<String> {
        if enabled && self.document.panels.len() == 1 {
            let active = self.document.active.clone();
            self.document.add().map_err(message)?;
            self.document.active = active;
        }
        self.document.enabled = enabled;
        self.snapshot_json()
    }

    pub fn add_panel(&mut self) -> Result<String> {
        self.document.add().map_err(message)?;
        self.snapshot_json()
    }

    pub fn select_panel(&mut self, id: &str) -> Result<String> {
        if !self.document.panels.iter().any(|p| p.id == id) {
            return Err(message("Unknown plot."));
        }
        self.document.active = id.into();
        self.snapshot_json()
    }

    pub fn remove_panel(&mut self, id: &str) -> Result<String> {
        self.document.remove(id).map_err(message)?;
        self.document.axis_pools.detach(id);
        self.snapshot_json()
    }

    pub fn workbook_axis_pools_json(&mut self, request_json: &str) -> Result<String> {
        let action: WorkbookAxisAction = serde_json::from_str(request_json).map_err(message)?;
        match action {
            WorkbookAxisAction::Resolve { panels } => {
                serde_json::to_string(&self.document.axis_pools.resolve(panels)).map_err(message)
            }
            action => {
                let mut pools = self.document.axis_pools.clone();
                pools.apply(action, &self.document.panels)?;
                self.document.axis_pools = pools;
                self.snapshot_json()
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
        let mut candidate = self.document.clone();
        candidate.assign_series(&request).map_err(message)?;
        self.document = candidate;
        self.snapshot_json()
    }

    pub fn arrange_series_json(&mut self, request_json: &str) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|error| message(error.to_string()))?;
        let expected = serde_json::to_value(&self.document).unwrap();
        if request["expected"] != expected {
            return Err(message(if request["lang"] == "TR" {
                "Grafikler değişti; menüyü kapatıp yeniden açın."
            } else {
                "Plots changed; close and reopen the menu."
            }));
        }
        let mut candidate = self.document.clone();
        candidate.arrange_series(&request).map_err(message)?;
        self.document = candidate;
        self.snapshot_json()
    }

    pub fn restore_json(&mut self, document_json: &str) -> Result<String> {
        let document: Document =
            serde_json::from_str(document_json).map_err(|e| message(e.to_string()))?;
        document.validate().map_err(message)?;
        document.axis_pools.validate(&document.panels)?;
        self.document = document;
        self.snapshot_json()
    }
}

impl Default for LayoutCore {
    fn default() -> Self {
        Self::new()
    }
}
pub mod points;
mod policy;
mod retained;
#[cfg(test)]
#[path = "tests.rs"]
mod source_tests;
mod style;
include!("workbook_axis_pools.rs");
