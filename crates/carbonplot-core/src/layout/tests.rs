use super::*;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:1814-2083
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_change_invalidates_source_and_destination_but_not_an_unrelated_panel() {
        let mut core = LayoutCore::new();
        core.enable_panels(true).unwrap();
        core.add_panel().unwrap();
        let mut state = core.panel_state().unwrap();
        let ids: Vec<_> = state["panels"]
            .as_array()
            .unwrap()
            .iter()
            .map(|panel| panel["id"].as_str().unwrap().to_owned())
            .collect();
        state["active"] = Value::from(ids[0].clone());
        state["panels"][0]["recipe"]["manual_series"] = serde_json::json!([{
            "name": "Signal", "x_sheet": "s", "y_sheet": "s",
            "x_range": [0, 0, 1, 0], "y_range": [0, 1, 1, 1],
        }]);
        core.restore_panel_settings(&state.to_string()).unwrap();
        let request = serde_json::json!({
            "target": ids[1], "indices": [0], "source_definitions": [], "target_definitions": [],
            "sheet_cells": {"s": [["1", "10"], ["2", "20"]]}, "lang": "EN",
        });
        let change = core
            .workbook_series_change("assign_series", request)
            .unwrap();
        assert_eq!(change["invalidated"], serde_json::json!([ids[0], ids[1]]));
        assert_eq!(change["state"]["panels"][2], state["panels"][2]);
        assert_eq!(change["changed"], true);
        assert_eq!(change["state"], core.panel_state().unwrap());
    }

    #[test]
    fn panel_refresh_keeps_analysis_and_scene_freshness_independent() {
        let mut core = LayoutCore::new();
        let mut analyzed = HashMap::new();
        let mut rendered = HashMap::new();
        assert!(core
            .workbook_panel_refresh_plan(1, &analyzed, &rendered)
            .unwrap()
            .is_empty());
        core.enable_panels(true).unwrap();
        let pending = core
            .workbook_panel_refresh_plan(1, &analyzed, &rendered)
            .unwrap();
        let [(id, Some(signature))] = pending.as_slice() else {
            panic!("one inactive panel should need its first render");
        };
        assert_ne!(id, &core.document.active);
        rendered.insert(id.clone(), (1, signature.clone()));
        assert_eq!(
            core.workbook_panel_refresh_plan(1, &analyzed, &rendered)
                .unwrap(),
            vec![(id.clone(), None)]
        );
        analyzed.insert(id.clone(), 1);
        assert!(core
            .workbook_panel_refresh_plan(1, &analyzed, &rendered)
            .unwrap()
            .is_empty());
        assert_eq!(
            core.workbook_panel_refresh_plan(2, &analyzed, &rendered)
                .unwrap(),
            pending
        );
        core.document
            .panels
            .iter_mut()
            .find(|panel| &panel.id == id)
            .unwrap()
            .recipe
            .x_title = "New title".into();
        let changed = core
            .workbook_panel_refresh_plan(1, &analyzed, &rendered)
            .unwrap();
        assert_eq!(changed[0].0, *id);
        assert_ne!(changed[0].1.as_ref(), Some(signature));
    }

    #[test]
    fn linked_navigation_rolls_back_both_axes_when_one_range_is_invalid() {
        let mut core = LayoutCore::new();
        let state = core.panel_state().unwrap();
        let panel = state["active"].as_str().unwrap();
        for axis in ["x", "y"] {
            core.panel_action(serde_json::json!({
                "action": "workbook_axis_pools",
                "request": {"assign": {"axis": axis, "pool": "A", "panels": [panel]}},
            }))
            .unwrap();
        }
        let before = core.panel_state().unwrap();
        let mut request = serde_json::json!({
            "panel": panel, "previous": [0., 10., 0., 20.], "automatic": [0., 10., 0., 20.],
            "local": null, "bounds": [1., 8., 5., 2.], "linked": [true, true],
            "basis": [{"logarithmic": false, "unit": "s"}, null],
        });
        assert!(core.navigate_workbook_axis_pools(request.clone()).is_err());
        assert_eq!(core.panel_state().unwrap(), before);

        request["bounds"] = serde_json::json!([1., 8., 2., 5.]);
        let result = core.navigate_workbook_axis_pools(request.clone()).unwrap();
        assert!(result["bounds"].is_null());
        assert_eq!(
            result["state"]["axis_pools"]["x"]["A"]["bounds"],
            serde_json::json!([1., 8.])
        );
        assert_eq!(
            result["state"]["axis_pools"]["y"]["A"]["bounds"],
            serde_json::json!([2., 5.])
        );

        request["bounds"] = serde_json::Value::Null;
        let result = core.navigate_workbook_axis_pools(request).unwrap();
        assert!(result["state"]["axis_pools"]["x"]["A"]["bounds"].is_null());
        assert!(result["state"]["axis_pools"]["y"]["A"]["bounds"].is_null());
    }

    #[test]
    fn panel_export_preserves_gaps_and_unused_grid_cells() {
        let core = LayoutCore::new();
        let (cell, extent, transforms) =
            core.panel_export_plan([2, 3], 5, &[[320, 210, 0, 0], [800, 350, 1, 2]]);
        assert_eq!(cell, [800, 420]);
        assert_eq!(extent, [2410, 845]);
        assert_eq!(transforms, [(0, 0, 2.5, 2.), (1610, 425, 1., 1.2)]);
    }

    #[test]
    fn workbook_export_uses_only_selected_panels_when_grid_is_disabled() {
        let core = LayoutCore::new();
        let panels = [
            ("plot2".into(), 1200, 900, Some([1, 0])),
            ("plot1".into(), 320, 210, Some([0, 0])),
        ];
        let (order, (cell, extent, transforms)) = core
            .workbook_panel_export_plan([1, 1], 5, false, Some("plot1"), &panels)
            .unwrap();
        assert_eq!(order, [1]);
        assert_eq!(cell, [640, 420]);
        assert_eq!(extent, cell);
        assert_eq!(transforms, [(0, 0, 2.0, 2.0)]);

        let (order, (_, extent, transforms)) = core
            .workbook_panel_export_plan([2, 2], 5, true, Some("plot1"), &panels)
            .unwrap();
        assert_eq!(order, [0, 1]);
        assert_eq!(extent, [2405, 1805]);
        assert_eq!(transforms[0], (0, 905, 1.0, 1.0));
        assert_eq!((transforms[1].0, transforms[1].1), (0, 0));
    }

    #[test]
    fn restored_panel_style_follows_bindings_and_preserves_unspecified_settings() {
        let core = LayoutCore::new();
        let recipe = serde_json::json!({
            "chart_type": "contour", "x_title": "", "y_title": "Saved title", "show_grid": false,
        });
        let saved = serde_json::json!({
            "chart_type": "line_markers", "plot_edit": {
                "config": {"grid_visible": true, "grid_minor_visible": true},
                "series": [{"color": "red"}, {"color": "blue"}],
                "binding_keys": ["first", "second"],
            }
        });
        let updated = core
            .restore_panel_style(
                &saved,
                &recipe,
                ["Suggested X".into(), "Suggested Y".into()],
                &["second".into(), "new".into(), "first".into()],
            )
            .unwrap();
        assert_eq!(
            updated,
            serde_json::json!({
                "config": {"x_axis_label": "Suggested X", "y_axis_label": "Saved title",
                           "grid_visible": false, "grid_major_visible": false, "plot_type": 17},
                "series": [{"color": "blue"}, {}, {"color": "red"}],
            })
        );
    }

    #[test]
    fn plot_edit_styles_follow_binding_identity_and_keep_legacy_positions() {
        let core = LayoutCore::new();
        let palette = ["#112233".into(), "#445566".into()];
        let ids = ["id-1".into(), "id-2".into(), "id-3".into()];
        let first = serde_json::json!({"width": 3});
        let replacement = serde_json::json!({"dash": [2, 5]});
        let third = serde_json::json!({"opacity": 75});
        let saved = [first.clone(), replacement.clone(), third.clone()];
        let bindings = ["shared".into(), "shared".into(), "other".into()];
        let current = ["other".into(), "shared".into(), "missing".into()];
        assert_eq!(
            core.plot_edit_styles(&saved, &[], &bindings, &current, &ids, &palette)
                .unwrap(),
            [third, replacement, serde_json::json!({})]
        );
        let older = core
            .plot_edit_styles(&saved[..1], &[], &[], &[], &ids, &palette)
            .unwrap();
        assert_eq!(older[0], first);
        assert_eq!(older[1]["color"], "#445566");
        assert_eq!(older[1]["marker"]["shape"], "square");
        assert_eq!(older[2]["marker"]["count"], 120);
    }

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
