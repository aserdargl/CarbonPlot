use super::*;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1814-2083
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_horizontal_changes_only_explicitly_inherited_series() {
        let state: SeriesBindings = serde_json::from_value(serde_json::json!({
            "shared_x": {"sheet": "s", "range": [0,0,1,0]},
            "manual_series": [
                {"name": "Shared", "x_source": "shared", "x_sheet": "s", "x_range": [0,0,1,0]},
                {"name": "Own", "x_source": "series", "x_sheet": "s", "x_range": [0,0,1,0]},
                {"name": "Legacy", "x_sheet": "s", "x_range": [0,0,1,0]}
            ]
        }))
        .unwrap();
        let result = edit_series_bindings(
            state,
            serde_json::json!({
                "action": "shared", "binding": {"sheet": "s", "range": [0,1,1,1]},
                "sheet_cells": {"s": [["1", "10"], ["2", "20"]]}
            }),
        )
        .unwrap();
        assert_eq!(
            result["manual_series"][0]["x_range"],
            serde_json::json!([0, 1, 1, 1])
        );
        for index in 1..=2 {
            assert_eq!(
                result["manual_series"][index]["x_range"],
                serde_json::json!([0, 0, 1, 0])
            );
        }
        let state = serde_json::from_value(result).unwrap();
        let draft = edit_series_bindings(state, serde_json::json!({"action": "draft"})).unwrap();
        assert_eq!(draft["own_x"], false);
        assert_eq!(
            draft["definition"]["x_range"],
            serde_json::json!([0, 1, 1, 1])
        );
    }

    #[test]
    fn commits_resolve_shared_or_private_x_without_silent_legacy_conversion() {
        let shared = serde_json::json!({"sheet": "s", "range": [1,0,3,0]});
        let mut state = serde_json::json!({"shared_x": shared, "manual_series": null});
        let mut definition = serde_json::json!({"name": "A", "y_range": [1,1,3,1], "y_sheet": "s"});
        state = edit_series_bindings(
            serde_json::from_value(state).unwrap(),
            serde_json::json!({"action": "commit", "definition": definition, "own_x": false}),
        )
        .unwrap();
        assert_eq!(state["manual_series"][0]["x_source"], "shared");
        definition["x_range"] = serde_json::json!([1, 2, 3, 2]);
        definition["x_sheet"] = Value::from("other");
        let result = edit_series_bindings(
            serde_json::from_value(state).unwrap(),
            serde_json::json!({"action": "commit", "definition": definition,
                              "own_x": true, "index": 0}),
        )
        .unwrap();
        assert_eq!(result["manual_series"][0]["x_sheet"], "other");
        assert_eq!(result["shared_x"], shared);
        let draft = edit_series_bindings(
            SeriesBindings::default(),
            serde_json::json!({"action": "draft", "definition": definition}),
        )
        .unwrap();
        assert_eq!(draft["own_x"], true);
        assert!(edit_series_bindings(
            SeriesBindings::default(),
            serde_json::json!({"action": "commit", "definition": definition})
        )
        .is_err());
    }

    #[test]
    fn shared_horizontal_rejects_missing_blank_and_rectangular_ranges_and_roundtrips() {
        for (sheet, range) in [
            ("missing", [0, 0, 0, 0]),
            ("s", [0, 0, 1, 1]),
            ("s", [1, 0, 0, 0]),
            ("s", [9, 0, 9, 0]),
            ("s", [0, 1, 0, 1]),
        ] {
            assert!(edit_series_bindings(
                SeriesBindings::default(),
                serde_json::json!({
                    "action": "shared", "binding": {"sheet": sheet, "range": range},
                    "sheet_cells": {"s": [["1", ""]]}
                })
            )
            .is_err());
        }
        let mut doc = Document::default();
        doc.panels[0].recipe.shared_x = Some(HorizontalRange {
            sheet: "s".into(),
            range: [0, 0, 1, 0],
        });
        doc.add().unwrap();
        let restored: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(
            restored.panels[0].recipe.shared_x.as_ref().unwrap().range,
            [0, 0, 1, 0]
        );
    }

    #[test]
    fn swapping_panels_preserves_identity_recipes_selection_and_grid() {
        let mut doc = Document::default();
        for _ in 0..3 {
            doc.add().unwrap();
        }
        doc.set_grid(2, 2).unwrap();
        doc.panels[0].recipe.y_title = "Force".into();
        doc.panels[0].recipe.view_bounds = Some([0., 1., 0., 10.]);
        let active = doc.active.clone();
        doc.swap_panels("plot1", "plot4").unwrap();
        assert_eq!(
            doc.panels
                .iter()
                .map(|panel| panel.id.as_str())
                .collect::<Vec<_>>(),
            ["plot4", "plot2", "plot3", "plot1"]
        );
        assert_eq!(doc.panels[3].recipe.y_title, "Force");
        assert_eq!(doc.panels[3].recipe.view_bounds, Some([0., 1., 0., 10.]));
        assert_eq!(doc.active, active);
        assert_eq!(doc.grid_shape(), (2, 2));
        let saved = serde_json::to_string(&doc).unwrap();
        assert!(doc.swap_panels("plot1", "missing").is_err());
        assert!(doc.swap_panels("missing", "plot2").is_err());
        doc.swap_panels("plot1", "plot1").unwrap();
        assert_eq!(serde_json::to_string(&doc).unwrap(), saved);
        let restored: Document = serde_json::from_str(&saved).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.panels[0].id, "plot4");
    }

    #[test]
    fn new_panel_keeps_appearance_but_never_inherits_data_bindings() {
        let mut doc = Document::default();
        let recipe = &mut doc.panels[0].recipe;
        recipe.chart_type = "area".into();
        recipe.manual_series = Some(vec![serde_json::json!({"name": "Steel"})]);
        recipe.disabled_series = vec!["Steel".into()];
        recipe.selected_range = Some([0, 0, 1, 1]);
        recipe.view_bounds = Some([0., 1., 0., 10.]);
        let original = serde_json::to_value(&doc.panels[0]).unwrap();
        doc.add().unwrap();
        let new = &doc.panels[1].recipe;
        assert_eq!(new.chart_type, "area");
        assert_eq!(new.manual_series, Some(vec![]));
        assert!(new.disabled_series.is_empty());
        assert!(new.shared_x.is_none());
        assert!(new.selected_range.is_none());
        assert!(new.view_bounds.is_none());
        assert_eq!(serde_json::to_value(&doc.panels[0]).unwrap(), original);
        let restored: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.panels[1].recipe.manual_series, Some(vec![]));
    }

    #[test]
    fn grid_preserves_recipes_and_grows_downward_when_full() {
        let mut doc = Document::default();
        doc.add().unwrap();
        doc.set_grid(2, 2).unwrap();
        doc.add().unwrap();
        doc.add().unwrap();
        assert_eq!(doc.grid_shape(), (2, 2));
        doc.add().unwrap();
        assert_eq!(doc.grid_shape(), (3, 2));
        assert_eq!(doc.panels.len(), 5);
        assert!(doc.set_grid(1, 2).is_err());
        assert!(doc.set_grid(0, 2).is_err());
        assert_eq!(doc.grid_shape(), (3, 2));
    }

    #[test]
    fn grid_roundtrip_and_legacy_single_row_are_supported() {
        let mut doc = Document::default();
        doc.add().unwrap();
        doc.set_grid(2, 1).unwrap();
        let json = serde_json::to_value(&doc).unwrap();
        let restored: Document = serde_json::from_value(json.clone()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.grid_shape(), (2, 1));
        let mut legacy = json;
        legacy.as_object_mut().unwrap().remove("grid");
        let restored: Document = serde_json::from_value(legacy).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.grid_shape(), (1, 2));
    }

    #[test]
    fn workspace_copy_keeps_complete_payload_recipe_and_bounds() {
        let mut recipe = Recipe {
            chart_type: "heatmap".into(),
            view_bounds: Some([0., 1., 2., 3.]),
            ..Recipe::default()
        };
        let analysis = serde_json::json!({
            "ok": true, "kpi": {"point_count": 2}, "suggested_title": "Stress",
            "series": [{"enabled": false, "points": [{"raw_y": 7, "y": 100}]}],
            "x_categories": ["Cold", "Hot"],
        });
        let result = workspace_snapshot(&recipe, analysis.clone()).unwrap();
        assert_eq!(result["analysis"], analysis);
        assert_eq!(result["recipe"]["chart_type"], "heatmap");
        assert_eq!(
            result["recipe"]["view_bounds"],
            serde_json::json!([0., 1., 2., 3.])
        );
        assert_eq!(result["name"], "CarbonPlot · Stress");
        assert!(workspace_snapshot(&recipe, serde_json::json!({"ok": true})).is_err());
        recipe.view_bounds = Some([1., 0., 2., 3.]);
        assert!(workspace_snapshot(&recipe, analysis).is_err());
    }

    #[test]
    fn panels_clone_independently_and_keep_previous_selection_on_delete() {
        let mut doc = Document::default();
        doc.panels[0].recipe.y_title = "Force".into();
        doc.add().unwrap();
        doc.panels[1].recipe.y_title = "Stress".into();
        assert_eq!(doc.panels[0].recipe.y_title, "Force");
        doc.remove("plot2").unwrap();
        assert_eq!(doc.active, "plot1");
        assert!(!doc.enabled);
        assert!(doc.remove("plot1").is_err());
    }

    #[test]
    fn layout_roundtrip_preserves_bindings_and_rejects_bad_documents() {
        let mut doc = Document::default();
        doc.panels[0].recipe.sheet_id = "sheet3".into();
        doc.panels[0].recipe.selected_range = Some([1, 2, 3, 4]);
        doc.panels[0].recipe.view_bounds = Some([0.0, 10.0, -2.0, 2.0]);
        doc.add().unwrap();
        let restored: Document =
            serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        restored.validate().unwrap();
        assert_eq!(restored.panels[1].recipe.sheet_id, "sheet3");
        assert_eq!(
            restored.panels[0].recipe.view_bounds,
            Some([0.0, 10.0, -2.0, 2.0])
        );
        assert_eq!(restored.panels[0].recipe.selected_range, Some([1, 2, 3, 4]));
        assert_eq!(restored.panels[1].recipe.manual_series, Some(vec![]));
        assert_eq!(restored.panels[1].recipe.selected_range, None);
        doc.panels[1].id = "plot1".into();
        assert!(doc.validate().is_err());
    }

    #[test]
    fn panel_capacity_and_recipe_values_are_validated() {
        let mut doc = Document::default();
        for _ in 1..PANEL_LIMIT {
            doc.add().unwrap();
        }
        assert!(doc.add().is_err());
        doc.validate().unwrap();
        doc.panels[0].recipe.chart_type = "unknown".into();
        assert!(doc.validate().is_err());
    }
}
