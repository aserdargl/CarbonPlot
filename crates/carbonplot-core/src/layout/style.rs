use super::*;
impl LayoutCore {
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
            if !matches!(styles[0]["marker"]["shape"].as_str(), None | Some("none")) {
                self.restore_main_line_arrays();
            }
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
            crate::main_plot::reframe(scene).map_err(message)?;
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
