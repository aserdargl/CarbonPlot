#![allow(dead_code)]
type Result<T> = std::result::Result<T, String>;
fn message(s: impl ToString) -> String {
    s.to_string()
}
use crate::presentation::presentation_profile;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:3-836
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

const PANEL_LIMIT: usize = 8;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HorizontalRange {
    sheet: String,
    range: [usize; 4],
}

impl HorizontalRange {
    fn validate(&self) -> std::result::Result<(), String> {
        let [top, left, bottom, right] = self.range;
        if self.sheet.is_empty() || top > bottom || left > right || (top != bottom && left != right)
        {
            return Err("Select a single contiguous row or column for the horizontal data.".into());
        }
        Ok(())
    }

    fn apply(&self, definition: &mut Value) {
        definition["x_sheet"] = Value::from(self.sheet.clone());
        definition["x_range"] = serde_json::json!(self.range);
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SeriesBindings {
    shared_x: Option<HorizontalRange>,
    manual_series: Option<Vec<Value>>,
}

// Legacy definitions remain independent, even when they happen to use the same X.
// Only an explicit shared source follows later changes to the chart's horizontal data.
fn edit_series_bindings(
    mut state: SeriesBindings,
    action: Value,
) -> std::result::Result<Value, String> {
    if let Some(shared) = &state.shared_x {
        shared.validate()?;
    }
    if state.manual_series.is_none()
        && matches!(action["action"].as_str(), Some("commit" | "remove"))
    {
        state.manual_series = Some(
            serde_json::from_value(
                action
                    .get("existing_series")
                    .cloned()
                    .unwrap_or(serde_json::json!([])),
            )
            .map_err(|error| error.to_string())?,
        );
    }
    match action["action"].as_str().unwrap_or("") {
        "draft" => {
            let mut definition = action["definition"].clone();
            let own_x = definition.is_object() && definition["x_source"] != "shared";
            if definition.is_null() {
                definition = serde_json::json!({"name": ""});
            }
            if !own_x {
                if let Some(shared) = &state.shared_x {
                    shared.apply(&mut definition);
                }
            }
            return Ok(serde_json::json!({"definition": definition, "own_x": own_x}));
        }
        "shared" => {
            let shared: HorizontalRange =
                serde_json::from_value(action["binding"].clone()).map_err(|e| e.to_string())?;
            shared.validate()?;
            let sheets: std::collections::HashMap<String, Vec<Vec<String>>> =
                serde_json::from_value(action["sheet_cells"].clone()).map_err(|e| e.to_string())?;
            if sheets
                .get(&shared.sheet)
                .and_then(|cells| crate::analysis::range_text(cells, shared.range))
                .is_none()
            {
                return Err("Choose nonempty horizontal cells from an existing sheet.".into());
            }
            for definition in state.manual_series.iter_mut().flatten() {
                if definition["x_source"] == "shared" {
                    shared.apply(definition);
                }
            }
            state.shared_x = Some(shared);
        }
        "commit" => {
            let mut definition = action["definition"].clone();
            if !definition.is_object() {
                return Err("Invalid series definition.".into());
            }
            if action["own_x"].as_bool().unwrap_or(false) {
                definition["x_source"] = Value::from("series");
            } else {
                state
                    .shared_x
                    .as_ref()
                    .ok_or("Choose the shared horizontal data first.")?
                    .apply(&mut definition);
                definition["x_source"] = Value::from("shared");
            }
            let definitions = state.manual_series.get_or_insert_with(Vec::new);
            if action["index"].is_null() {
                definition["id"] = Value::from(crate::coordinates::new_identity());
                definitions.push(definition);
            } else {
                let index = action["index"].as_u64().ok_or("Series no longer exists.")? as usize;
                let previous = definitions.get(index).ok_or("Series no longer exists.")?;
                definition["id"] = previous.get("id").cloned().unwrap_or_else(|| {
                    Value::from(crate::coordinates::series_identity("legacy", previous))
                });
                *definitions
                    .get_mut(index)
                    .ok_or("Series no longer exists.")? = definition;
            }
        }
        "remove" => {
            let definitions = state
                .manual_series
                .as_mut()
                .ok_or("Series no longer exists.")?;
            let index = action["index"].as_u64().ok_or("Series no longer exists.")? as usize;
            if index >= definitions.len() {
                return Err("Series no longer exists.".into());
            }
            definitions.remove(index);
        }
        _ => return Err("Unknown series action.".into()),
    }
    serde_json::to_value(state).map_err(|e| e.to_string())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegendPlacement {
    horizontal_anchor: String,
    vertical_anchor: String,
    horizontal_margin: f64,
    vertical_margin: f64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AxisTitlePosition {
    position: Option<[f64; 2]>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Recipe {
    legend_names: std::collections::BTreeMap<String, String>,
    axis_label_positions: std::collections::BTreeMap<String, AxisTitlePosition>,
    legend_order: Vec<String>,
    legend_placement: Option<LegendPlacement>,
    legend_size: Option<[f64; 2]>,
    view_3d: Option<Value>,
    annotations: AnnotationState,
    sheet_id: String,
    block_index: usize,
    header_mode: String,
    orientation: String,
    x_mode: String,
    normalization: String,
    disabled_series: Vec<String>,
    selected_range: Option<[usize; 4]>,
    exclude_totals: bool,
    manual_series: Option<Vec<Value>>,
    shared_x: Option<HorizontalRange>,
    chart_type: String,
    palette: String,
    theme: String,
    log_x: bool,
    log_y: bool,
    log_y2: bool,
    reverse_x: bool,
    reverse_y: bool,
    minor_ticks: bool,
    log_superscript: bool,
    y_break_mode: String,
    y_break_start: Option<f64>,
    y_break_end: Option<f64>,
    y2_series: Vec<String>,
    y2_title: String,
    top_x_mode: String,
    top_x_scale: f64,
    top_x_offset: f64,
    top_x_title: String,
    replicate_mode: String,
    error_display: String,
    fit_mode: String,
    show_fit_equation: bool,
    contour_levels: usize,
    surface_yaw: f64,
    surface_pitch: f64,
    show_labels: bool,
    show_grid: bool,
    x_title: String,
    y_title: String,
    view_bounds: Option<[f64; 4]>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            legend_names: std::collections::BTreeMap::new(),
            axis_label_positions: std::collections::BTreeMap::new(),
            legend_order: Vec::new(),
            legend_placement: None,
            legend_size: None,
            view_3d: None,
            annotations: AnnotationState::default(),
            sheet_id: String::new(),
            block_index: 0,
            header_mode: "auto".into(),
            orientation: "rows_as_series".into(),
            x_mode: "auto".into(),
            normalization: "raw".into(),
            disabled_series: vec![],
            selected_range: None,
            exclude_totals: true,
            manual_series: None,
            shared_x: None,
            chart_type: "line_markers".into(),
            palette: "carbon_vivid".into(),
            theme: "ivory".into(),
            log_x: false,
            log_y: false,
            log_y2: false,
            reverse_x: false,
            reverse_y: false,
            minor_ticks: false,
            log_superscript: true,
            y_break_mode: "none".into(),
            y_break_start: None,
            y_break_end: None,
            y2_series: vec![],
            y2_title: String::new(),
            top_x_mode: "none".into(),
            top_x_scale: 1.0,
            top_x_offset: 0.0,
            top_x_title: String::new(),
            replicate_mode: "none".into(),
            error_display: "both".into(),
            fit_mode: "none".into(),
            show_fit_equation: true,
            contour_levels: 10,
            surface_yaw: -38.0,
            surface_pitch: 28.0,
            show_labels: true,
            show_grid: true,
            x_title: String::new(),
            y_title: String::new(),
            view_bounds: None,
        }
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct AnnotationState {
    overlays: Vec<Value>,
    scan_overlays: Vec<Value>,
}

impl AnnotationState {
    fn validate(&self) -> std::result::Result<(), String> {
        let mut ids = HashSet::new();
        for overlay in self.overlays.iter().chain(self.scan_overlays.iter()) {
            let kind = overlay["kind"].as_str().unwrap_or("");
            if ![
                "point", "line", "text", "box", "circle", "triangle", "polygon", "scan",
            ]
            .contains(&kind)
            {
                return Err("Invalid CarbonPlot annotation kind.".into());
            }
            if let Some(id) = overlay.get("object_id").and_then(Value::as_str) {
                if id.is_empty() || !ids.insert(id) {
                    return Err("Invalid or duplicate annotation identity.".into());
                }
            }
        }
        Ok(())
    }
}

impl Recipe {
    fn validate(&self) -> std::result::Result<(), String> {
        if self
            .legend_names
            .iter()
            .any(|(key, text)| key.trim().is_empty() || text.trim().is_empty())
        {
            return Err("Invalid legend names".into());
        }
        for (axis, style) in &self.axis_label_positions {
            if !matches!(axis.as_str(), "x" | "y")
                || style
                    .position
                    .is_some_and(|p| p.iter().any(|v| !v.is_finite() || !(0. ..=1.).contains(v)))
            {
                return Err("Invalid axis title position".into());
            }
        }
        if self.legend_order.iter().any(|key| key.is_empty())
            || self
                .legend_order
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                != self.legend_order.len()
        {
            return Err("Invalid legend order".into());
        }
        if let Some(p) = &self.legend_placement {
            if !matches!(p.horizontal_anchor.as_str(), "left" | "center" | "right")
                || !matches!(p.vertical_anchor.as_str(), "top" | "center" | "bottom")
                || ![p.horizontal_margin, p.vertical_margin]
                    .iter()
                    .all(|v| v.is_finite())
            {
                return Err("Invalid legend placement".into());
            }
        }
        if self
            .legend_size
            .is_some_and(|size| size.iter().any(|v| !v.is_finite() || *v <= 0.))
        {
            return Err("Invalid legend size".into());
        }
        if let Some(view) = self.view_3d.as_ref() {
            crate::scene3d::validate_view(view.clone())?;
        }
        self.annotations.validate()?;
        if let Some(shared) = &self.shared_x {
            shared.validate()?;
        }
        if self.view_bounds.is_some_and(|[x0, x1, y0, y1]| {
            ![x0, x1, y0, y1].iter().all(|v| v.is_finite()) || x0 >= x1 || y0 >= y1
        }) {
            return Err("Invalid plot view bounds.".into());
        }
        if self.y_break_start.is_some_and(|v| !v.is_finite())
            || self.y_break_end.is_some_and(|v| !v.is_finite())
        {
            return Err("Invalid Y-break bounds.".into());
        }
        if !self.top_x_scale.is_finite() || !self.top_x_offset.is_finite() {
            return Err("Invalid secondary X transform.".into());
        }
        if !(4..=24).contains(&self.contour_levels) {
            return Err("Invalid contour levels count.".into());
        }
        if !self.surface_yaw.is_finite() || !self.surface_pitch.is_finite() {
            return Err("Invalid 3D surface camera.".into());
        }
        for (value, allowed) in [
            (
                self.header_mode.as_str(),
                &["auto", "banner_and_header", "single_header", "none"][..],
            ),
            (
                self.orientation.as_str(),
                &["rows_as_series", "cols_as_series"][..],
            ),
            (
                self.x_mode.as_str(),
                &["auto", "numeric", "categorical"][..],
            ),
            (
                self.normalization.as_str(),
                &["raw", "row_max_pct", "first_pct", "total_share_pct"][..],
            ),
            (
                self.chart_type.as_str(),
                &[
                    "line_markers",
                    "smooth_markers",
                    "grouped_bar",
                    "stacked_bar",
                    "area",
                    "heatmap",
                    "contour",
                    "surface_3d",
                ][..],
            ),
            (
                self.palette.as_str(),
                &[
                    "carbon_vivid",
                    "okabe_ito",
                    "thermal",
                    "viridis",
                    "cobalt_amber",
                ][..],
            ),
            (
                self.theme.as_str(),
                &["ivory", "carbon", "oceanic", "publication"][..],
            ),
            (self.y_break_mode.as_str(), &["none", "auto", "manual"][..]),
            (
                self.top_x_mode.as_str(),
                &[
                    "none",
                    "celsius_kelvin",
                    "arrhenius",
                    "reciprocal",
                    "linear",
                ][..],
            ),
            (
                self.replicate_mode.as_str(),
                &["none", "sd", "se", "ci95"][..],
            ),
            (self.error_display.as_str(), &["both", "bars", "band"][..]),
            (
                self.fit_mode.as_str(),
                &[
                    "none",
                    "linear",
                    "poly2",
                    "poly3",
                    "exp",
                    "power",
                    "arrhenius",
                    "boltzmann",
                ][..],
            ),
        ] {
            if !allowed.contains(&value) {
                return Err(format!("Invalid plot option: {value}"));
            }
        }
        if self
            .selected_range
            .is_some_and(|[top, left, bottom, right]| top > bottom || left > right)
        {
            return Err("Invalid plot cell range.".into());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    id: String,
    recipe: Recipe,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grid {
    rows: usize,
    columns: usize,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    version: u8,
    enabled: bool,
    active: String,
    next_id: u64,
    panels: Vec<Panel>,
    #[serde(default)]
    grid: Option<Grid>,
}

impl Default for Document {
    fn default() -> Self {
        Self {
            version: 1,
            enabled: false,
            active: "plot1".into(),
            next_id: 2,
            panels: vec![Panel {
                id: "plot1".into(),
                recipe: Recipe::default(),
            }],
            grid: None,
        }
    }
}

impl Document {
    fn arrange_series(&mut self, request: &Value) -> std::result::Result<(), String> {
        let tr = request["lang"].as_str().unwrap_or("TR") == "TR";
        let error = |turkish: &str, english: &str| {
            if tr {
                turkish.to_owned()
            } else {
                english.to_owned()
            }
        };
        let source_count = self.panels.len();
        let new_count = request["new_panels"]
            .as_u64()
            .ok_or("Invalid panel count.")? as usize;
        if new_count > PANEL_LIMIT - source_count {
            return Err(error(
                "En fazla sekiz grafik kullanılabilir.",
                "At most eight plots are supported.",
            ));
        }
        let active = self.active.clone();
        let mut new_ids = Vec::new();
        for _ in 0..new_count {
            self.add()?;
            new_ids.push(self.active.clone());
            self.active = active.clone();
        }
        let mut definitions = Vec::new();
        for panel in &self.panels[..source_count] {
            definitions.push(match &panel.recipe.manual_series {
                Some(bindings) => bindings.clone(),
                None => {
                    serde_json::from_value::<Vec<Value>>(request["definitions"][&panel.id].clone())
                        .map_err(|e| e.to_string())?
                }
            });
        }
        let assignments = request["assignments"]
            .as_array()
            .ok_or("Invalid assignments.")?;
        let total: usize = definitions.iter().map(Vec::len).sum();
        if assignments.len() != total {
            return Err(error(
                "Seri listesi değişti; menüyü yeniden açın.",
                "Series changed; reopen the menu.",
            ));
        }
        let mut seen = HashSet::new();
        let mut members = vec![Vec::new(); self.panels.len()];
        let mut disabled = vec![Vec::new(); self.panels.len()];
        let mut y2_assigned = vec![Vec::new(); self.panels.len()];
        let mut changed = HashSet::new();
        // Keep each destination's surviving series first, then append incoming
        // series in source order, matching the quick assignment action.
        let mut ordered: Vec<_> = assignments.iter().collect();
        ordered.sort_by_key(|assignment| assignment["source"] != assignment["target"]);
        for assignment in ordered {
            let source = assignment["source"]
                .as_str()
                .ok_or("Invalid source plot.")?;
            let index = assignment["index"]
                .as_u64()
                .ok_or("Invalid series index.")? as usize;
            let source_index = self.panels[..source_count]
                .iter()
                .position(|panel| panel.id == source)
                .ok_or("Unknown source plot.")?;
            if !seen.insert((source_index, index)) {
                return Err("Duplicate series assignment.".into());
            }
            let mut definition = definitions[source_index]
                .get(index)
                .ok_or("Unknown series.")?
                .clone();
            let target = assignment["target"]
                .as_str()
                .ok_or("Invalid target plot.")?;
            let target = if let Some(ordinal) = target.strip_prefix("new:") {
                new_ids
                    .get(ordinal.parse::<usize>().map_err(|e| e.to_string())?)
                    .ok_or("Unknown new plot.")?
            } else {
                target
            };
            let target_index = self
                .panels
                .iter()
                .position(|panel| panel.id == target)
                .ok_or("Unknown target plot.")?;
            let name = definition["name"]
                .as_str()
                .ok_or("Invalid series name.")?
                .to_owned();
            if members[target_index]
                .iter()
                .any(|other: &Value| other["name"] == name)
            {
                return Err(if tr {
                    format!("Hedef grafikte '{name}' adlı bir seri zaten var.")
                } else {
                    format!("A series named '{name}' already exists in the target plot.")
                });
            }
            if source_index != target_index {
                changed.insert(source_index);
                changed.insert(target_index);
                if definition["x_source"] == "shared" {
                    definition["x_source"] = Value::from("series");
                }
            }
            if self.panels[source_index]
                .recipe
                .disabled_series
                .contains(&name)
            {
                disabled[target_index].push(name.clone());
            }
            if self.panels[source_index].recipe.y2_series.contains(&name) {
                y2_assigned[target_index].push(name);
            }
            members[target_index].push(definition);
        }
        if !changed.is_empty() && self.panels.len() > 1 {
            self.enabled = true;
        }
        for index in changed {
            let recipe = &mut self.panels[index].recipe;
            if !members[index].is_empty() {
                let analysis: Value = serde_json::from_str(&crate::analysis::carbon_plot_analyze_json(
                    &serde_json::json!({"manual_series": members[index], "sheet_cells": request["sheet_cells"],
                        "normalization": recipe.normalization, "disabled_series": disabled[index],
                        "lang": request["lang"].as_str().unwrap_or("TR")}).to_string(),
                ).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                if analysis["ok"] != true {
                    return Err(analysis["message"]
                        .as_str()
                        .unwrap_or("Incompatible series.")
                        .into());
                }
            }
            recipe.manual_series = Some(std::mem::take(&mut members[index]));
            recipe.disabled_series = std::mem::take(&mut disabled[index]);
            recipe.y2_series = std::mem::take(&mut y2_assigned[index]);
            recipe.view_bounds = None;
        }
        self.validate()
    }

    fn assign_series(&mut self, request: &Value) -> std::result::Result<(), String> {
        let source_index = self.active_index();
        let source_id = self.active.clone();
        let indices: Vec<usize> = serde_json::from_value(request["indices"].clone())
            .map_err(|error| error.to_string())?;
        let source = self.panels[source_index]
            .recipe
            .manual_series
            .clone()
            .unwrap_or(
                serde_json::from_value(request["source_definitions"].clone())
                    .map_err(|error| error.to_string())?,
            );
        let selected: HashSet<usize> = indices.iter().copied().collect();
        if selected.is_empty()
            || selected.len() != indices.len()
            || selected.iter().any(|index| *index >= source.len())
        {
            return Err("Select existing series to assign.".into());
        }
        let target_id = if let Some(id) = request["target"].as_str() {
            id.to_owned()
        } else {
            self.add()?;
            self.active.clone()
        };
        let target_index = self
            .panels
            .iter()
            .position(|panel| panel.id == target_id)
            .ok_or("Unknown target plot.")?;
        if target_index == source_index {
            return Err("Choose another plot.".into());
        }
        let mut target = self.panels[target_index]
            .recipe
            .manual_series
            .clone()
            .unwrap_or(
                serde_json::from_value(request["target_definitions"].clone())
                    .map_err(|error| error.to_string())?,
            );
        let mut remaining = Vec::new();
        let disabled = self.panels[source_index].recipe.disabled_series.clone();
        let source_y2 = self.panels[source_index].recipe.y2_series.clone();
        let mut moved_names = HashSet::new();
        for (index, mut definition) in source.into_iter().enumerate() {
            if selected.contains(&index) {
                let name = definition["name"]
                    .as_str()
                    .ok_or("Invalid series name.")?
                    .to_owned();
                if target.iter().any(|other| other["name"] == name) {
                    return Err(format!(
                        "A series named '{name}' already exists in the target plot."
                    ));
                }
                // The resolved X binding travels with the series; a destination's
                // shared horizontal control must not silently rebind it later.
                if definition["x_source"] == "shared" {
                    definition["x_source"] = Value::from("series");
                }
                if disabled.contains(&name) {
                    self.panels[target_index]
                        .recipe
                        .disabled_series
                        .push(name.clone());
                }
                if source_y2.contains(&name) {
                    self.panels[target_index]
                        .recipe
                        .y2_series
                        .push(name.clone());
                }
                moved_names.insert(name);
                target.push(definition);
            } else {
                remaining.push(definition);
            }
        }
        let recipe = &mut self.panels[target_index].recipe;
        let analysis: Value = serde_json::from_str(&crate::analysis::carbon_plot_analyze_json(
            &serde_json::json!({
                "manual_series": target, "sheet_cells": request["sheet_cells"],
                "normalization": recipe.normalization, "disabled_series": recipe.disabled_series,
                "lang": request["lang"].as_str().unwrap_or("TR"),
            }).to_string(),
        ).map_err(|error| error.to_string())?).map_err(|error| error.to_string())?;
        if analysis["ok"] != true {
            return Err(analysis["message"]
                .as_str()
                .unwrap_or("Incompatible series.")
                .into());
        }
        recipe.manual_series = Some(target);
        recipe.view_bounds = None;
        let recipe = &mut self.panels[source_index].recipe;
        recipe.manual_series = Some(remaining);
        recipe
            .disabled_series
            .retain(|name| !moved_names.contains(name));
        recipe.y2_series.retain(|name| !moved_names.contains(name));
        self.active = source_id;
        self.enabled = true;
        self.validate()
    }

    fn swap_panels(&mut self, source: &str, target: &str) -> std::result::Result<(), String> {
        let source_index = self
            .panels
            .iter()
            .position(|panel| panel.id == source)
            .ok_or("Unknown source plot.")?;
        let target_index = self
            .panels
            .iter()
            .position(|panel| panel.id == target)
            .ok_or("Unknown target plot.")?;
        self.panels.swap(source_index, target_index);
        Ok(())
    }

    fn grid_shape(&self) -> (usize, usize) {
        self.grid
            .map_or((1, self.panels.len()), |grid| (grid.rows, grid.columns))
    }

    fn set_grid(&mut self, rows: usize, columns: usize) -> std::result::Result<(), String> {
        if !(1..=PANEL_LIMIT).contains(&rows)
            || !(1..=PANEL_LIMIT).contains(&columns)
            || rows * columns < self.panels.len()
        {
            return Err("The grid must have 1–8 rows/columns and room for every plot.".into());
        }
        self.grid = Some(Grid { rows, columns });
        Ok(())
    }

    fn active_index(&self) -> usize {
        self.panels
            .iter()
            .position(|p| p.id == self.active)
            .unwrap()
    }

    fn add(&mut self) -> std::result::Result<(), String> {
        if self.panels.len() >= PANEL_LIMIT {
            return Err("At most eight plots are supported.".into());
        }
        let mut panel = self.panels[self.active_index()].clone();
        // A new plot keeps presentation defaults, but owns an empty binding list.
        // None would regenerate the source pivot and duplicate the previous plot.
        panel.recipe.manual_series = Some(Vec::new());
        panel.recipe.annotations = AnnotationState::default();
        panel.recipe.shared_x = None;
        panel.recipe.disabled_series.clear();
        panel.recipe.y2_series.clear();
        panel.recipe.selected_range = None;
        panel.recipe.view_bounds = None;
        panel.recipe.legend_placement = None;
        panel.recipe.legend_size = None;
        panel.recipe.legend_order.clear();
        panel.recipe.legend_names.clear();
        panel.recipe.axis_label_positions.clear();
        panel.id = format!("plot{}", self.next_id);
        self.next_id += 1;
        self.active = panel.id.clone();
        self.panels.push(panel);
        if let Some(grid) = &mut self.grid {
            grid.rows = grid.rows.max(self.panels.len().div_ceil(grid.columns));
        }
        self.enabled = true;
        Ok(())
    }

    fn remove(&mut self, id: &str) -> std::result::Result<(), String> {
        if self.panels.len() == 1 {
            return Err("Keep at least one plot.".into());
        }
        let index = self
            .panels
            .iter()
            .position(|p| p.id == id)
            .ok_or("Unknown plot.")?;
        self.panels.remove(index);
        if self.active == id {
            self.active = self.panels[index.saturating_sub(1)].id.clone();
        }
        if self.panels.len() == 1 {
            self.enabled = false;
        }
        Ok(())
    }

    fn validate(&self) -> std::result::Result<(), String> {
        let mut ids = HashSet::new();
        if self.version != 1
            || self.panels.is_empty()
            || self.panels.len() > PANEL_LIMIT
            || !self.panels.iter().any(|p| p.id == self.active)
            || self.next_id == u64::MAX
        {
            return Err("Invalid plot layout.".into());
        }
        for panel in &self.panels {
            let ordinal = panel
                .id
                .strip_prefix("plot")
                .and_then(|id| id.parse::<u64>().ok());
            if !ids.insert(&panel.id) || !ordinal.is_some_and(|n| n > 0 && n < self.next_id) {
                return Err("Invalid plot identity.".into());
            }
            panel.recipe.validate()?;
        }
        if let Some(grid) = self.grid {
            if !(1..=PANEL_LIMIT).contains(&grid.rows)
                || !(1..=PANEL_LIMIT).contains(&grid.columns)
                || grid.rows * grid.columns < self.panels.len()
            {
                return Err("Invalid plot grid.".into());
            }
        }
        Ok(())
    }
}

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
    main_pick_index: Option<crate::picking::PickIndex>,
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
            main_pick_index: None,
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
        self.snapshot_json()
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
        self.document = document;
        self.snapshot_json()
    }
}
impl LayoutCore {
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:918-951
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
    pub fn validate_3d_state_json(&self, state_json: &str) -> Result<String> {
        let value: Value = serde_json::from_str(state_json).map_err(|e| message(e.to_string()))?;
        Ok(crate::scene3d::validate_view(value)
            .map_err(message)?
            .to_string())
    }
    pub fn create_scene_3d(&self, input_json: &str) -> Result<crate::scene3d::Scene3D> {
        crate::scene3d::Scene3D::from_json(input_json)
    }
    pub fn scene_3d_raster_plan(
        &self,
        width: f64,
        height: f64,
        dpr: f64,
        export_scale: f64,
        antialias: bool,
        interacting: bool,
    ) -> Result<(usize, usize, f64)> {
        crate::scene3d::raster_plan(width, height, dpr, export_scale, antialias, interacting)
            .map_err(message)
    }
    pub fn set_annotations_json(&mut self, panel: &str, annotations_json: &str) -> Result<String> {
        let annotations: AnnotationState =
            serde_json::from_str(annotations_json).map_err(|e| message(e.to_string()))?;
        annotations.validate().map_err(message)?;
        let target = self
            .document
            .panels
            .iter_mut()
            .find(|p| p.id == panel)
            .ok_or_else(|| message("Plot no longer exists."))?;
        target.recipe.annotations = annotations;
        self.snapshot_json()
    }
    pub fn object_identity(&self) -> String {
        crate::coordinates::new_identity()
    }
    pub fn coordinate_map_json(
        &self,
        projection_json: &str,
        points_json: &str,
        from_screen: bool,
    ) -> Result<String> {
        let projection: crate::coordinates::Projection =
            serde_json::from_str(projection_json).map_err(|e| message(e.to_string()))?;
        projection.validate().map_err(message)?;
        let points: Vec<[f64; 2]> =
            serde_json::from_str(points_json).map_err(|e| message(e.to_string()))?;
        serde_json::to_string(
            &points
                .into_iter()
                .map(|p| projection.map(p, from_screen))
                .collect::<Vec<_>>(),
        )
        .map_err(|e| message(e.to_string()))
    }

    pub fn series_identity_json(&self, graph: &str, series_json: &str) -> Result<String> {
        let series: Value =
            serde_json::from_str(series_json).map_err(|e| message(e.to_string()))?;
        Ok(crate::coordinates::series_identity(graph, &series))
    }

    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1085-1144
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
    pub fn main_plot_screen_key(
        &self,
        state_json: &str,
        data_layer: bool,
    ) -> Result<Option<String>> {
        use sha2::{Digest, Sha256};
        let mut state: Value =
            serde_json::from_str(state_json).map_err(|e| message(e.to_string()))?;
        let width = state["width"].as_f64().unwrap_or(0.);
        let height = state["height"].as_f64().unwrap_or(0.);
        let dpr = state["dpr"].as_f64().unwrap_or(0.);
        if state["opaque"] != true
            || !width.is_finite()
            || !height.is_finite()
            || !dpr.is_finite()
            || width <= 0.
            || height <= 0.
            || dpr <= 0.
            || (width * dpr).ceil() * (height * dpr).ceil() > 16_000_000.
            || !self
                .main_result
                .as_ref()
                .is_some_and(|r| r["result"]["main_scene"]["native_points"] == true)
        {
            return Ok(None);
        }
        let mut digest = Sha256::new();
        digest.update(self.main_generation.to_le_bytes());
        if !data_layer {
            if let Some(series) = self
                .main_result
                .as_ref()
                .and_then(|r| r["result"]["analysis"]["series"].as_array())
            {
                for entry in series {
                    digest.update(entry["name"].to_string().as_bytes());
                    digest.update([0]);
                }
            }
        }
        if data_layer {
            if let Some(state) = state.as_object_mut() {
                state.remove("_legend_placement");
                state.remove("_legend_order");
                state.remove("_legend_size");
                state.remove("_axis_title_preview");
                state.remove("_axis_multiplier_preview");
            }
            for field in ["_edit_config", "_presentation_profile"] {
                if let Some(config) = state[field].as_object_mut() {
                    config.retain(|key, _| {
                        !key.starts_with("legend_") && !key.starts_with("_publication_legend")
                    });
                }
            }
            digest.update(state.to_string().as_bytes());
        } else {
            digest.update(state_json.as_bytes());
        }
        Ok(Some(format!("{:x}", digest.finalize())))
    }

    pub fn main_plot_grid(
        &self,
        axis: &str,
        minimum: f64,
        maximum: f64,
        width: f64,
        height: f64,
    ) -> Result<(Vec<f64>, Vec<f64>)> {
        let result = self
            .main_result
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        Ok(crate::axes::main_grid_ticks(
            &result["result"]["plot_edit"]["config"],
            axis,
            minimum,
            maximum,
            width,
            height,
        ))
    }

    pub fn main_plot_shared_origin_labels(&self, x: [f64; 4], y: [f64; 4]) -> bool {
        crate::axes::shared_origin_labels(x, y)
    }

    pub fn main_plot_tick_label(&self, value: f64, axis: &str) -> Result<String> {
        let result = self
            .main_result
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        let scene = &result["result"];
        Ok(crate::axes::main_tick_label(
            value,
            scene["main_scene"]["axis_powers"][axis]
                .as_i64()
                .unwrap_or(0) as i32,
            scene["plot_edit"]["config"]["axis_tick_digits"]
                .as_u64()
                .unwrap_or(0) as usize,
        ))
    }
    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1268-1651
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
    pub fn main_plot_snapshot_json(&mut self, request_json: &str) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|e| message(e.to_string()))?;
        let result = crate::main_plot::prepare(&request).map_err(message)?;
        self.main_pick_index = None;
        self.main_request = Some(request);
        let serialized = result.to_string();
        self.main_result = Some(result);
        Ok(serialized)
    }

    pub fn main_plot_view_json(&mut self, camera_json: &str) -> Result<String> {
        let camera: [f64; 2] =
            serde_json::from_str(camera_json).map_err(|e| message(e.to_string()))?;
        if camera.iter().any(|v| !v.is_finite()) {
            return Err(message("Invalid CarbonPlot camera"));
        }
        let request = self
            .main_request
            .as_mut()
            .ok_or_else(|| message("No main scene"))?;
        request["camera"] = serde_json::json!(camera);
        let result = crate::main_plot::prepare(request).map_err(message)?;
        let serialized = result.to_string();
        self.main_result = Some(result);
        Ok(serialized)
    }

    pub fn main_plot_style_json(
        &mut self,
        config_json: &str,
        styles_json: &str,
        names: Option<Vec<String>>,
    ) -> Result<String> {
        let config: Value =
            serde_json::from_str(config_json).map_err(|e| message(e.to_string()))?;
        let styles: Value =
            serde_json::from_str(styles_json).map_err(|e| message(e.to_string()))?;
        let request = self
            .main_request
            .as_mut()
            .ok_or_else(|| message("No main scene"))?;
        if config["plot_type"] != request["config"]["plot_type"] {
            return Err(message("Chart type change requires scene preparation"));
        }
        let result = self
            .main_result
            .as_mut()
            .ok_or_else(|| message("No main scene"))?;
        let reproject = result["result"]["main_scene"]["kind"] == "xyz"
            && (config["zero_origin"] != request["config"]["zero_origin"]
                || config["zero_origin_y"] != request["config"]["zero_origin_y"]);
        if let Some(names) = &names {
            crate::main_plot::rename_series(request, result, names).map_err(message)?;
        }
        request["config"] = config.clone();
        for (i, entry) in request["entries"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .enumerate()
        {
            entry["style"] = styles[i].clone();
        }
        if reproject {
            *result = crate::main_plot::prepare(request).map_err(message)?;
            return Ok(result.to_string());
        }
        let scene = &mut result["result"];
        let (x_title, y_title) = crate::main_plot::axis_titles(request);
        scene["main_scene"]["legend_style"] = crate::main_plot::legend_style(&config);
        scene["plot_edit"] = serde_json::json!({"config":config,"series":styles});
        scene["recipe"]["x_title"] = x_title;
        scene["recipe"]["y_title"] = y_title;
        scene["recipe"]["show_grid"] = config["grid_visible"].clone();
        crate::main_plot::reframe(scene);
        crate::main_plot::restyle_markers(scene);
        Ok(result.to_string())
    }

    pub fn presentation_profile_json(&self, theme: &str) -> String {
        presentation_profile(theme).to_string()
    }

    pub fn axis_plan_json(
        &self,
        request_json: &str,
        units: &dyn crate::units::UnitResolver,
    ) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|e| message(e.to_string()))?;
        let result = crate::axes::compute_axis_plan(&request, units).map_err(message)?;
        Ok(result.to_string())
    }

    /// Qt measures glyphs on the target paint device; Rust owns the row rhythm.
    pub fn legend_row_height(&self, font_height: f64) -> Result<f64> {
        if !font_height.is_finite() || font_height <= 0. {
            return Err(message("Invalid legend font height"));
        }
        Ok((font_height + 5.).max(20.))
    }

    /// Move by whole device pixels, preserving the legend's raster phase at
    /// fractional Windows scaling instead of reshaping glyphs on every move.
    pub fn legend_drag_delta(&self, delta: [f64; 2], dpr: f64) -> Result<(f64, f64)> {
        if !dpr.is_finite() || dpr <= 0. || delta.iter().any(|v| !v.is_finite()) {
            return Err(message("Invalid legend drag geometry"));
        }
        Ok((
            (delta[0] * dpr).round() / dpr,
            (delta[1] * dpr).round() / dpr,
        ))
    }

    /// Bound user-sized legend geometry without changing fonts or source data.
    pub fn legend_size(
        &self,
        requested: [f64; 2],
        viewport: [f64; 2],
        minimum: [f64; 2],
    ) -> Result<(f64, f64)> {
        if requested
            .iter()
            .chain(&viewport)
            .chain(&minimum)
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            return Err(message("Invalid legend size"));
        }
        let bound = |i: usize| {
            requested[i]
                .max(minimum[i].min(viewport[i]))
                .min(viewport[i])
        };
        Ok((bound(0), bound(1)))
    }

    /// Legacy repeated bindings have no object id. Distinguish their occurrences
    /// without tying unrelated series to labels or absolute source indices.
    pub fn legend_keys_json(&self, definitions_json: &str) -> Result<Vec<String>> {
        let definitions: Vec<Value> =
            serde_json::from_str(definitions_json).map_err(|e| message(e.to_string()))?;
        let mut occurrences = std::collections::HashMap::<String, usize>::new();
        Ok(definitions
            .iter()
            .map(|definition| {
                let identity = crate::coordinates::series_identity("carbon-legend", definition);
                let count = occurrences.entry(identity.clone()).or_default();
                let key = serde_json::json!([identity, *count]).to_string();
                *count += 1;
                key
            })
            .collect())
    }

    pub fn legend_order(
        &self,
        keys: Vec<String>,
        order: Vec<String>,
        selected: Option<Vec<String>>,
        first: bool,
    ) -> Result<Vec<String>> {
        use std::collections::HashSet;
        let known: HashSet<_> = keys.iter().cloned().collect();
        if known.len() != keys.len() || keys.iter().any(|k| k.is_empty()) {
            return Err(message("Legend source identities must be unique"));
        }
        let mut seen = HashSet::new();
        let current: Vec<_> = order
            .into_iter()
            .chain(keys.iter().cloned())
            .filter(|key| known.contains(key) && seen.insert(key.clone()))
            .collect();
        let selected: HashSet<_> = selected.unwrap_or_default().into_iter().collect();
        let (mut picked, mut rest): (Vec<_>, Vec<_>) =
            current.into_iter().partition(|key| selected.contains(key));
        if first {
            picked.append(&mut rest);
            Ok(picked)
        } else {
            rest.append(&mut picked);
            Ok(rest)
        }
    }

    pub fn science_plan_json(
        &self,
        request_json: &str,
        units: &dyn crate::units::UnitResolver,
    ) -> Result<String> {
        let request: Value =
            serde_json::from_str(request_json).map_err(|e| message(e.to_string()))?;
        let result = crate::science::compute_science_plan(&request, units).map_err(message)?;
        Ok(result.to_string())
    }

    pub fn series_bindings_json(&self, state_json: &str, action_json: &str) -> Result<String> {
        let state: SeriesBindings =
            serde_json::from_str(state_json).map_err(|e| message(e.to_string()))?;
        let action: Value =
            serde_json::from_str(action_json).map_err(|e| message(e.to_string()))?;
        let result = edit_series_bindings(state, action).map_err(message)?;
        Ok(result.to_string())
    }

    pub fn plot_edit_config_json(
        &self,
        snapshot_json: &str,
        defaults_json: &str,
    ) -> Result<String> {
        let snapshot: Value =
            serde_json::from_str(snapshot_json).map_err(|e| message(e.to_string()))?;
        let mut config: Value =
            serde_json::from_str(defaults_json).map_err(|e| message(e.to_string()))?;
        if let Some(saved) = snapshot.get("plot_edit").and_then(|s| s.get("config")) {
            config
                .as_object_mut()
                .ok_or_else(|| message("Invalid config"))?
                .extend(
                    saved
                        .as_object()
                        .ok_or_else(|| message("Invalid saved config"))?
                        .clone(),
                );
        } else {
            let recipe = &snapshot["recipe"];
            for (field, source, fallback) in [
                ("x_axis_label", "x_title", "suggested_x_label"),
                ("y_axis_label", "y_title", "suggested_y_label"),
            ] {
                let label = recipe[source]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .or_else(|| snapshot["analysis"][fallback].as_str())
                    .unwrap_or("");
                config[field] = Value::from(label);
            }
            config["plot_type"] = Value::from(match recipe["chart_type"].as_str().unwrap_or("") {
                "smooth_markers" => 13,
                "grouped_bar" => 10,
                "stacked_bar" => 14,
                "area" => 15,
                "heatmap" => 16,
                "contour" => 17,
                "surface_3d" => 18,
                _ => 2,
            });
            config["grid_visible"] = recipe["show_grid"].clone();
            config["grid_major_visible"] = recipe["show_grid"].clone();
            config["grid_minor_visible"] = Value::from(false);
            config["x_tick"] = Value::from(0);
            config["y_tick"] = Value::from(0);
            config["x_grid_subdivisions"] = Value::from(0);
            config["y_grid_subdivisions"] = Value::from(0);
            config["legend_columns"] = Value::from(1);
            config["legend_rows"] = Value::from(
                snapshot["analysis"]["series"]
                    .as_array()
                    .map_or(1, Vec::len),
            );
            if let Some(fields) = presentation_profile(recipe["theme"].as_str().unwrap_or(""))
                ["plot_edit"]
                .as_object()
            {
                config.as_object_mut().unwrap().extend(fields.clone());
            }
        }
        serde_json::to_string(&config).map_err(|e| message(e.to_string()))
    }

    pub fn apply_plot_edit_json(
        &self,
        snapshot_json: &str,
        config_json: &str,
        series_json: &str,
    ) -> Result<String> {
        let mut snapshot: Value =
            serde_json::from_str(snapshot_json).map_err(|e| message(e.to_string()))?;
        let config: Value =
            serde_json::from_str(config_json).map_err(|e| message(e.to_string()))?;
        let series: Value =
            serde_json::from_str(series_json).map_err(|e| message(e.to_string()))?;
        let mode = config["plot_type"].as_i64().unwrap_or(2);
        let chart = match mode {
            0..=2 => "line_markers",
            3 | 10 => "grouped_bar",
            13 => "smooth_markers",
            14 => "stacked_bar",
            15 => "area",
            16 => "heatmap",
            17 => "contour",
            18 => "surface_3d",
            _ => return Err(message("Unsupported CarbonPlot chart type")),
        };
        let mut recipe: Recipe = serde_json::from_value(snapshot["recipe"].clone())
            .map_err(|e| message(e.to_string()))?;
        if recipe.chart_type != chart {
            recipe.view_bounds = None;
        }
        recipe.chart_type = chart.into();
        recipe.x_title = config["x_axis_label"].as_str().unwrap_or("").into();
        recipe.y_title = config["y_axis_label"].as_str().unwrap_or("").into();
        recipe.show_grid = config["grid_visible"].as_bool().unwrap_or(true);
        recipe.validate().map_err(message)?;
        snapshot["recipe"] = serde_json::to_value(recipe).unwrap();
        // Config and series styles are intentionally lossless host documents.
        // Numerical analysis is never touched by a presentation edit.
        snapshot["plot_edit"] = serde_json::json!({"config": config, "series": series});
        serde_json::to_string(&snapshot).map_err(|e| message(e.to_string()))
    }

    pub fn plot_edit_zero_bounds(
        &self,
        mut bounds: [f64; 4],
        config_json: &str,
        numeric_x: bool,
        log_x: bool,
        log_y: bool,
    ) -> Result<[f64; 4]> {
        let config: Value =
            serde_json::from_str(config_json).map_err(|e| message(e.to_string()))?;
        for (offset, enabled) in [
            (0, numeric_x && !log_x && config["zero_origin"] == true),
            (2, !log_y && config["zero_origin_y"] == true),
        ] {
            if enabled {
                bounds[offset] = 0.;
                if bounds[offset + 1] <= 0. {
                    bounds[offset + 1] = 1.;
                }
            }
        }
        Ok(bounds)
    }

    pub fn plot_edit_ticks_json(
        &self,
        minimum: f64,
        maximum: f64,
        step: f64,
        subdivisions: usize,
    ) -> String {
        let mut major = Vec::new();
        let mut minor = Vec::new();
        if minimum.is_finite()
            && maximum.is_finite()
            && step.is_finite()
            && step > 0.
            && maximum > minimum
        {
            let first = (minimum / step).floor();
            let count = ((maximum - minimum) / step).ceil() as usize;
            if count <= 1000 {
                for index in 0..=count + 1 {
                    let value = (first + index as f64) * step;
                    if value >= minimum && value <= maximum {
                        major.push(value);
                    }
                    for sub in 1..=subdivisions.min(50) {
                        let value = value + step * sub as f64 / (subdivisions.min(50) + 1) as f64;
                        if value > minimum && value < maximum {
                            minor.push(value);
                        }
                    }
                }
            }
        }
        serde_json::json!({"major": major, "minor": minor}).to_string()
    }

    pub fn plot_edit_range_json(
        &self,
        snapshot_json: &str,
        axis: &str,
        range_json: &str,
        automatic_json: &str,
        reset: bool,
    ) -> Result<String> {
        let parse =
            |text: &str| serde_json::from_str::<Value>(text).map_err(|e| message(e.to_string()));
        let mut snapshot = parse(snapshot_json)?;
        let mut recipe: Recipe = serde_json::from_value(snapshot["recipe"].clone())
            .map_err(|e| message(e.to_string()))?;
        let automatic: [f64; 4] =
            serde_json::from_str(automatic_json).map_err(|e| message(e.to_string()))?;
        let mut bounds = recipe.view_bounds.unwrap_or(automatic);
        if !["x", "y"].contains(&axis) {
            return Err(message("Invalid axis"));
        }
        let offset = if axis == "x" { 0 } else { 2 };
        if !snapshot["axis_auto"].is_object() {
            snapshot["axis_auto"] = serde_json::json!({"x": recipe.view_bounds.is_none(), "y": recipe.view_bounds.is_none()});
        }
        if reset {
            bounds[offset..offset + 2].copy_from_slice(&automatic[offset..offset + 2]);
        } else {
            let mut range: [f64; 2] =
                serde_json::from_str(range_json).map_err(|e| message(e.to_string()))?;
            if range.iter().any(|v| !v.is_finite()) || range[0] >= range[1] {
                return Err(message("Invalid axis range"));
            }
            let is_matrix = matches!(
                recipe.chart_type.as_str(),
                "heatmap" | "contour" | "surface_3d"
            );
            let use_log =
                (axis == "y" && recipe.log_y && !is_matrix && recipe.chart_type != "stacked_bar")
                    || (axis == "x" && recipe.log_x && !is_matrix);
            if use_log {
                if range[0] <= 0. {
                    return Err(message("Log range must be positive"));
                }
                range = [range[0].log10(), range[1].log10()];
            }
            bounds[offset..offset + 2].copy_from_slice(&range);
        }
        snapshot["axis_auto"][axis] = Value::from(reset);
        recipe.view_bounds =
            if snapshot["axis_auto"]["x"] == true && snapshot["axis_auto"]["y"] == true {
                None
            } else {
                Some(bounds)
            };
        recipe.validate().map_err(message)?;
        snapshot["recipe"] = serde_json::to_value(recipe).unwrap();
        Ok(snapshot.to_string())
    }

    // Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:954-1012
    // Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
    pub fn main_plot_style(
        &mut self,
        config: Value,
        styles: Value,
        names: Option<Vec<String>>,
    ) -> Result<Value> {
        if self
            .main_result
            .as_ref()
            .is_some_and(|r| r["result"]["main_scene"]["native_points"] == true)
        {
            let request = self
                .main_request
                .as_mut()
                .ok_or_else(|| message("No main scene"))?;
            if config["plot_type"] != request["config"]["plot_type"] {
                return Err(message("Chart type change requires scene preparation"));
            }
            if let Some(names) = &names {
                crate::main_plot::rename_series(request, self.main_result.as_mut().unwrap(), names)
                    .map_err(message)?;
            }
            request["config"] = config.clone();
            for (i, entry) in request["entries"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                entry["style"] = styles[i].clone();
            }
            let result = self.main_result.as_mut().unwrap();
            let scene = &mut result["result"];
            let (x, y) = crate::main_plot::axis_titles(request);
            scene["main_scene"]["legend_style"] = crate::main_plot::legend_style(&config);
            scene["plot_edit"] = serde_json::json!({"config":config,"series":styles});
            scene["recipe"]["x_title"] = x;
            scene["recipe"]["y_title"] = y;
            scene["recipe"]["show_grid"] = config["grid_visible"].clone();
            crate::main_plot::reframe(scene);
        } else {
            self.main_plot_style_json(&config.to_string(), &styles.to_string(), names)?;
        }
        let result = self
            .main_result
            .as_ref()
            .ok_or_else(|| message("No main scene"))?;
        Ok(result.clone())
    }
}
