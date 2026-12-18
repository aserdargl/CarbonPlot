use super::Recipe;
use serde_json::{json, Map, Value};

pub const WORKBOOK_PREFERENCE_KEYS: &[&str] = &[
    "chart_type",
    "orientation",
    "header_mode",
    "x_mode",
    "normalization",
    "palette",
    "theme",
    "log_x",
    "log_y",
    "log_y2",
    "reverse_x",
    "reverse_y",
    "minor_ticks",
    "log_superscript",
    "y_break_mode",
    "y_break_start",
    "y_break_end",
    "y2_title",
    "top_x_mode",
    "top_x_scale",
    "top_x_offset",
    "top_x_title",
    "replicate_mode",
    "error_display",
    "fit_mode",
    "show_fit_equation",
    "contour_levels",
    "surface_yaw",
    "surface_pitch",
    "show_labels",
    "show_grid",
    "sidebar_visible",
    "view_mode",
    "exclude_totals",
    "appearance_expanded",
    "axes_expanded",
    "science_expanded",
    "advanced_expanded",
    "x_title",
    "y_title",
];

/// Normalize saved values and apply only valid edits to the workbook's settings.
pub fn merge_workbook_preferences(saved: &Map<String, Value>, edits: &Map<String, Value>) -> Value {
    let recipe = Recipe::default();
    let recipe_defaults = serde_json::to_value(&recipe).expect("serializable recipe defaults");
    let choices = recipe.option_choices();
    let preferences = WORKBOOK_PREFERENCE_KEYS
        .iter()
        .map(|&key| {
            let default = match key {
                "view_mode" => json!("split"),
                "sidebar_visible" => json!(true),
                "appearance_expanded"
                | "axes_expanded"
                | "science_expanded"
                | "advanced_expanded" => json!(false),
                _ => recipe_defaults
                    .get(key)
                    .expect("known recipe preference")
                    .clone(),
            };
            let allowed = choices
                .iter()
                .find(|entry| entry.0 == key)
                .map(|entry| entry.2);
            let value = [edits.get(key), saved.get(key)]
                .into_iter()
                .flatten()
                .find_map(|value| normalize(key, value, &default, allowed))
                .unwrap_or(default);
            (key.to_owned(), value)
        })
        .collect();
    Value::Object(preferences)
}

fn normalize(key: &str, value: &Value, default: &Value, allowed: Option<&[&str]>) -> Option<Value> {
    match key {
        "view_mode" => allowed_string(value, &["split", "graph", "table"]),
        "y_break_start" | "y_break_end" if value.is_null() => Some(Value::Null),
        "y_break_start" | "y_break_end" | "top_x_scale" | "top_x_offset" | "surface_yaw"
        | "surface_pitch" => {
            let number = value.as_f64().filter(|number| number.is_finite())?;
            if key == "top_x_scale" && number.abs() < 1e-12 {
                return Some(default.clone());
            }
            Some(Value::from(number))
        }
        "contour_levels" => {
            let integer = value.as_number()?;
            // serde_json retains arbitrary-size JSON numbers. Clamp integers
            // without turning an integral-looking float or bool into a level.
            let token = integer.to_string();
            if !token
                .trim_start_matches('-')
                .bytes()
                .all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            let bound = if token.starts_with('-') { 4 } else { 24 };
            Some(Value::from(
                integer.as_i64().map_or(bound, |n| n.clamp(4, 24)),
            ))
        }
        _ if allowed.is_some() => allowed_string(value, allowed.unwrap_or_default()),
        _ if default.is_string() => value.as_str().map(Value::from),
        _ => value.as_bool().map(Value::from),
    }
}

fn allowed_string(value: &Value, allowed: &[&str]) -> Option<Value> {
    value
        .as_str()
        .filter(|text| allowed.contains(text))
        .map(Value::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_preferences_and_partial_updates_preserve_types_and_range() {
        let saved = json!({"fit_mode": "linear", "log_x": true, "view_mode": "table",
                           "y_break_start": -1, "y_break_end": 2.5, "contour_levels": 30});
        let edits = json!({"fit_mode": "invalid", "log_x": 1, "view_mode": "graph",
                           "y_break_start": null, "contour_levels": 9.0, "top_x_scale": 0});
        let result =
            merge_workbook_preferences(saved.as_object().unwrap(), edits.as_object().unwrap());
        assert_eq!(result["fit_mode"], "linear");
        assert_eq!(result["log_x"], true);
        assert_eq!(result["view_mode"], "graph");
        assert_eq!(result["y_break_start"], Value::Null);
        assert_eq!(result["y_break_end"], 2.5);
        assert_eq!(result["contour_levels"], 24);
        assert_eq!(result["top_x_scale"], 1.0);
        assert_eq!(
            result.as_object().unwrap().len(),
            WORKBOOK_PREFERENCE_KEYS.len()
        );
    }
}
