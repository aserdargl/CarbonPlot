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
    fn option_choices(&self) -> [(&'static str, &str, &'static [&'static str]); 12] {
        [
            (
                "header_mode",
                self.header_mode.as_str(),
                &["auto", "banner_and_header", "single_header", "none"][..],
            ),
            (
                "orientation",
                self.orientation.as_str(),
                &["rows_as_series", "cols_as_series"][..],
            ),
            (
                "x_mode",
                self.x_mode.as_str(),
                &["auto", "numeric", "categorical"][..],
            ),
            (
                "normalization",
                self.normalization.as_str(),
                &["raw", "row_max_pct", "first_pct", "total_share_pct"][..],
            ),
            (
                "chart_type",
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
                "palette",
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
                "theme",
                self.theme.as_str(),
                &["ivory", "carbon", "oceanic", "publication"][..],
            ),
            (
                "y_break_mode",
                self.y_break_mode.as_str(),
                &["none", "auto", "manual"][..],
            ),
            (
                "top_x_mode",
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
                "replicate_mode",
                self.replicate_mode.as_str(),
                &["none", "sd", "se", "ci95", "sd_xy", "se_xy", "ci95_xy"][..],
            ),
            (
                "error_display",
                self.error_display.as_str(),
                &["both", "bars", "band"][..],
            ),
            (
                "fit_mode",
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
        ]
    }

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
            crate::scene3d::validate_view(view.clone()).map_err(|e| e.to_string())?;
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
        for (_, value, allowed) in self.option_choices() {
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
    #[serde(default, skip_serializing_if = "WorkbookAxisPools::is_empty")]
    axis_pools: WorkbookAxisPools,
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
            axis_pools: WorkbookAxisPools::default(),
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
                let analysis = crate::analysis::analyze_matrix_value(
                    serde_json::json!({"manual_series": members[index], "sheet_cells": request["sheet_cells"],
                        "normalization": recipe.normalization, "disabled_series": disabled[index],
                        "lang": request["lang"].as_str().unwrap_or("TR")}),
                ).map_err(|e| e.to_string())?;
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

    fn assign_series(&mut self, request: &Value) -> std::result::Result<[String; 2], String> {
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
        let analysis = crate::analysis::analyze_matrix_value(
            serde_json::json!({
                "manual_series": target, "sheet_cells": request["sheet_cells"],
                "normalization": recipe.normalization, "disabled_series": recipe.disabled_series,
                "lang": request["lang"].as_str().unwrap_or("TR"),
            }),
        ).map_err(|error| error.to_string())?;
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
        self.active.clone_from(&source_id);
        self.enabled = true;
        self.validate()?;
        Ok([source_id, target_id])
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
