use super::*;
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
        crate::main_plot::reframe(scene).map_err(message)?;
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
}
