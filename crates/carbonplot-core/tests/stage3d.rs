// Adapted native expectations; source root D:/MySoftware/Datenburg/tests/:
// test_carbon_plot_assignment_menu.py:125-161 SHA-256 35a72a83663a52b93ff7d8db3ca330bdcc647ba68c3067db44d11055d1938aa7
// test_carbon_plot_multiplot.py:93-121,195-222,348-360,398-423 SHA-256 b98ad56b4901cef2a2bf85cd64c3714ad0348394ee03fb22ffa35d971a71112a
// test_carbon_plot_range_highlights.py:30-44,71-111 SHA-256 cd74c4f0988a3fc0e540aae515d7d0153a97a767374fd9774ee2f2a8e279f737
// test_carbon_plot_series_management.py:53-69 SHA-256 8560c1f4da610abcfa860975f808182fb9795f0a28a793971039169b72956fbc
// test_carbon_plot_shared_horizontal.py:43-161 SHA-256 794c43adeab5f7bb509ba9866d424e28b08e841fcc5eada84bd2f00b6c9723d3
// test_carbon_plot_sheet_tabs.py:36-95,158-170 SHA-256 798c1619ddb4194b005264ed5c068c526252d6d67b6f5071bfea664abada45f2
use carbonplot_core::{
    analysis::carbon_plot_analyze_json,
    layout::{points::OwnedPoints, LayoutCore},
    workbook::WorkbookCore,
};
use serde_json::{json, Value};
fn value(s: String) -> Value {
    serde_json::from_str(&s).unwrap()
}
fn binding(name: &str, column: usize) -> Value {
    json!({"name":name,"x_source":"shared","x_sheet":"s","y_sheet":"s","x_range":[0,0,1,0],"y_range":[0,column,1,column]})
}

// Native expectations: test_carbon_plot_assignment_menu.py:125-161.
#[test]
fn batch_same_name_swap_and_invalid_batches_are_atomic() {
    let mut layout = LayoutCore::new();
    let mut state = value(layout.set_enabled(true).unwrap());
    for i in 0..2 {
        state["panels"][i]["recipe"]["manual_series"] = json!([binding("A", i + 1)]);
    }
    state["panels"][0]["recipe"]["disabled_series"] = json!(["A"]);
    layout.restore_json(&state.to_string()).unwrap();
    let request = json!({"expected":state,"new_panels":0,"definitions":{},"lang":"EN","sheet_cells":{"s":[["1","10","30"],["2","20","40"]]},"assignments":[{"source":"plot1","index":0,"target":"plot2"},{"source":"plot2","index":0,"target":"plot1"}]});
    let before = layout.snapshot_json().unwrap();
    for case in 0..5 {
        let mut bad = request.clone();
        match case {
            0 => bad["assignments"][1]["target"] = json!("plot2"),
            1 => {
                bad["assignments"].as_array_mut().unwrap().pop();
            }
            2 => bad["assignments"][1] = bad["assignments"][0].clone(),
            3 => bad["assignments"][0]["index"] = json!(9),
            _ => bad["new_panels"] = json!(7),
        }
        assert!(layout.arrange_series_json(&bad.to_string()).is_err());
        assert_eq!(layout.snapshot_json().unwrap(), before);
    }
    let result = value(layout.arrange_series_json(&request.to_string()).unwrap());
    assert_eq!(
        result["panels"][1]["recipe"]["disabled_series"],
        json!(["A"])
    );
    assert_eq!(result["panels"][0]["recipe"]["disabled_series"], json!([]));
    assert_eq!(
        result["panels"][1]["recipe"]["manual_series"][0]["x_source"],
        "series"
    );
    assert!(layout
        .arrange_series_json(&request.to_string())
        .unwrap_err()
        .contains("reopen"));
}

// Native expectations: test_carbon_plot_multiplot.py:398-423.
#[test]
fn assignment_keeps_private_x_disabled_and_y2_and_rejects_mixed_axes() {
    let mut layout = LayoutCore::new();
    let mut state = value(layout.set_enabled(true).unwrap());
    state["panels"][0]["recipe"]["manual_series"] = json!([binding("Shared", 1)]);
    for field in ["disabled_series", "y2_series"] {
        state["panels"][0]["recipe"][field] = json!(["Shared"]);
    }
    layout.restore_json(&state.to_string()).unwrap();
    let request = json!({"target":"plot2","indices":[0],"source_definitions":[],"target_definitions":[],"sheet_cells":{"s":[["1","10","a"],["2","20","b"]]},"lang":"EN"});
    let mut result = value(layout.assign_series_json(&request.to_string()).unwrap());
    assert_eq!(
        result["panels"][1]["recipe"]["manual_series"][0]["x_source"],
        "series"
    );
    for field in ["disabled_series", "y2_series"] {
        assert_eq!(result["panels"][1]["recipe"][field], json!(["Shared"]));
    }
    let mut categorical = binding("Categorical", 1);
    categorical["x_range"] = json!([0, 2, 1, 2]);
    result["panels"][0]["recipe"]["manual_series"] = json!([categorical]);
    layout.restore_json(&result.to_string()).unwrap();
    let before = layout.snapshot_json().unwrap();
    assert!(layout.assign_series_json(&request.to_string()).is_err());
    for indices in [json!([]), json!([9]), json!([0, 0])] {
        let mut bad = request.clone();
        bad["indices"] = indices;
        bad["target"] = Value::Null;
        assert!(layout.assign_series_json(&bad.to_string()).is_err());
        assert_eq!(layout.snapshot_json().unwrap(), before);
    }
}

// Native expectations: multiplot legend/title/restore validations.
#[test]
fn panel_presentation_and_corrupt_restore_keep_committed_state() {
    let mut layout = LayoutCore::new();
    let mut recipe = value(layout.snapshot_json().unwrap())["panels"][0]["recipe"].clone();
    recipe["legend_placement"] = json!({"horizontal_anchor":"right","vertical_anchor":"bottom","horizontal_margin":7.,"vertical_margin":9.});
    recipe["legend_size"] = json!([180., 80.]);
    recipe["legend_names"] = json!({"binding::1":"Numune ε"});
    recipe["axis_label_positions"] = json!({"x":{"position":[0.3,0.7]}});
    let saved = layout.save_active_json(&recipe.to_string()).unwrap();
    for invalid in [
        json!({"z":{"position":[0.,0.]}}),
        json!({"x":{"position":[-0.1,0.5]}}),
        json!({"y":{"position":[0.5,1.1]}}),
        json!({"x":{"position":[1.]}}),
        json!({"x":{"position":[0.5,0.5],"unknown":1}}),
    ] {
        let mut bad = recipe.clone();
        bad["axis_label_positions"] = invalid;
        assert!(layout.save_active_json(&bad.to_string()).is_err());
        assert_eq!(layout.snapshot_json().unwrap(), saved);
    }
    for invalid in ["{", "null", "{}"] {
        assert!(layout.restore_json(invalid).is_err());
        assert_eq!(layout.snapshot_json().unwrap(), saved);
    }
    let mut bad = value(saved.clone());
    bad["version"] = json!(255);
    assert!(layout.restore_json(&bad.to_string()).is_err());
    assert_eq!(layout.snapshot_json().unwrap(), saved);
    assert_eq!(
        layout
            .legend_size([1000., 1.], [300., 200.], [50., 40.])
            .unwrap(),
        (300., 40.)
    );
    let added = value(layout.add_panel().unwrap());
    for field in ["legend_placement", "legend_size"] {
        assert!(added["panels"][1]["recipe"][field].is_null());
    }
    assert_eq!(added["panels"][1]["recipe"]["legend_names"], json!({}));
    let keys = vec!["a".into(), "b".into(), "c".into()];
    assert_eq!(
        layout
            .legend_order(
                keys,
                vec!["stale".into(), "b".into(), "b".into()],
                Some(vec!["a".into(), "c".into()]),
                true
            )
            .unwrap(),
        vec!["a", "c", "b"]
    );
}

// Native expectations: range_highlights distinct colors, shared owners, drafts.
#[test]
fn ranges_keep_owners_drafts_and_sheet_identity_without_mutation() {
    let mut w = WorkbookCore::new();
    w.apply_json(r#"{"action":"add","name":"Data"}"#).unwrap();
    let before = w.snapshot_json().unwrap();
    let series = json!([{"name":"First","x_range":[1,0,2,0],"y_range":[1,1,2,1]}, {"name":"Second","x_range":[1,0,2,0],"y_range":[1,2,2,2]}]);
    let marks = value(
        w.range_highlights_json(&json!({"series":series}).to_string())
            .unwrap(),
    );
    assert_eq!(marks.as_array().unwrap().len(), 4);
    assert_eq!(marks[2]["overlap"], 1);
    let colors: std::collections::HashSet<_> = marks
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["color"].as_str().unwrap())
        .collect();
    assert_eq!(colors.len(), 4);
    let draft=value(w.range_highlights_json(&json!({"series":series,"draft":{"index":0,"name":"Renamed draft","x_range":[1,0,2,0]}}).to_string()).unwrap());
    assert_eq!(draft.as_array().unwrap().len(), 3);
    assert_eq!(draft[2]["draft"], true);
    assert_eq!(draft[2]["name"], "Renamed draft");
    for bounds in [
        json!([2, 0, 1, 0]),
        json!([0, 0, 2, 2]),
        json!([0, 0, 999, 0]),
    ] {
        assert_eq!(
            value(
                w.range_highlights_json(&json!({"series":[{"x_range":bounds}]}).to_string())
                    .unwrap()
            ),
            json!([])
        );
    }
    assert_eq!(w.snapshot_json().unwrap(), before);
}

// Native expectations: sheet_tabs inactive rename/close; workbook host history.
#[test]
fn workbook_identity_opaque_state_history_sizes_and_restore_atomicity() {
    let mut w = WorkbookCore::new();
    w.apply_json(r#"{"action":"add","name":"First","cells":[["1"]]}"#)
        .unwrap();
    w.apply_json(r#"{"action":"add","name":"Second"}"#).unwrap();
    let renamed = value(
        w.apply_json(r#"{"action":"rename","id":"sheet1","name":"Renamed"}"#)
            .unwrap(),
    );
    assert_eq!(renamed["document"]["active"], "sheet2");
    w.apply_json(r#"{"action":"select","id":"sheet1"}"#)
        .unwrap();
    let state = json!({"version":7,"unknown_host_payload":{"formula":"=1+1","selection":[2,3]}});
    w.apply_json(&json!({"action":"spreadsheet","id":"sheet1","cells":[["2"]],"state":state,"rows":30,"columns":12,"column_widths":[[0,155]],"row_heights":[[1,35]]}).to_string()).unwrap();
    let saved = value(w.snapshot_json().unwrap());
    assert_eq!(saved["document"]["sheets"][0]["datasheet_state"], state);
    assert_eq!(
        value(w.apply_json(r#"{"action":"undo"}"#).unwrap())["document"]["sheets"][0]["cells"],
        json!([["1"]])
    );
    w.apply_json(r#"{"action":"redo"}"#).unwrap();
    let before = w.snapshot_json().unwrap();
    let document = value(before.clone())["document"].clone();
    for case in 0..4 {
        let mut bad = document.clone();
        match case {
            0 => bad["active"] = json!("deleted"),
            1 => bad["sheets"][1]["id"] = json!("sheet1"),
            2 => bad["sheets"][1]["name"] = json!("renamed"),
            _ => bad["sheets"][0]["rows"] = json!(0),
        }
        assert!(w.restore_json(&bad.to_string()).is_err());
        assert_eq!(w.snapshot_json().unwrap(), before);
    }
    let restored = value(w.restore_json(&document.to_string()).unwrap());
    assert_eq!(restored["document"], document);
    assert_eq!(restored["can_undo"], false);
    assert_eq!(w.sheet_tab_commands("sheet1")[1], ("close".into(), true));
    let survivor = value(
        w.apply_json(r#"{"action":"remove","id":"sheet2"}"#)
            .unwrap(),
    );
    assert_eq!(survivor["document"]["active"], "sheet1");
    assert!(w.sheet_tab_commands("sheet2").is_empty());
    assert!(w
        .apply_json(r#"{"action":"remove","id":"sheet1"}"#)
        .is_err());
}

// test_carbon_plot_series_management.py:53-69, exact sparse pivot recipe.
#[test]
fn sparse_pivot_bindings_preserve_all_normalizations_and_orientations() {
    let cells = json!([
        ["", "", "", "", "", ""],
        ["", "Material", "300K", "100K", "Total", "200K"],
        ["", "A", "10", "", "50", "20"],
        ["", "Total", "40", "50", "60", "70"],
        ["", "B", "3", "6", "9", "12"]
    ]);
    for orientation in ["rows_as_series", "cols_as_series"] {
        for normalization in ["raw", "first_pct", "row_max_pct", "total_share_pct"] {
            let original=value(carbon_plot_analyze_json(&json!({"cells":cells,"selected_range":[1,1,4,5],"header_mode":"single_header","orientation":orientation,"normalization":normalization}).to_string()).unwrap());
            let mut definitions = original["series_definitions"].clone();
            for d in definitions.as_array_mut().unwrap() {
                d["x_sheet"] = json!("sheet");
                d["y_sheet"] = json!("sheet");
            }
            let retained=value(carbon_plot_analyze_json(&json!({"cells":cells,"manual_series":definitions,"sheet_cells":{"sheet":cells},"normalization":normalization}).to_string()).unwrap());
            assert_eq!(retained["ok"], true);
            for key in [
                "series",
                "heatmap",
                "kpi",
                "x_categories",
                "x_positions",
                "x_is_numeric",
                "suggested_title",
                "suggested_x_label",
                "suggested_y_label",
            ] {
                assert_eq!(retained[key], original[key], "{key}");
            }
        }
    }
}

#[test]
fn owned_points_keep_source_gaps_identity_and_independent_ownership() {
    let mut entry = json!({"x":[1.,null,3.],"y":[2.,4.,6.],"indices":["r1","gap","r3"]});
    let points = OwnedPoints::from_entry(&entry);
    entry["x"][2] = json!(99.);
    assert_eq!(points.len(), 2);
    assert_eq!(points.get(1).unwrap()["source_index"], 2);
    assert_eq!(points.get(1).unwrap()["row_identity"], "r3");
    assert_eq!(points.get(1).unwrap()["x"], 3.);
    assert!(points.get(2).is_none());
}

#[test]
fn retained_main_delegates_geometry_pick_style_and_revisions() {
    use carbonplot_core::{main_plot, paint};
    let mut l = LayoutCore::new();
    assert_eq!(
        l.main_plot_pick([0., 1., 0., 1.], [0., 0., 100., 100.], [0., 0.], 1.)
            .unwrap_err(),
        "No main scene"
    );
    let request = json!({"config":{"plot_type":2},"entries":[{"id":"raw","name":"A","indices":["r0","gap","r2"],"x":[0.,1.,2.],"y":[1.,null,3.],"style":{"color":"#2563EB","style":1,"width":2,"marker":{"shape":"circle","size":7}}}]});
    let (mut expected, paths) = main_plot::prepare_render(&request).unwrap();
    expected["result"]["main_scene"]["geometry_revision"] = json!(1);
    let result = l.main_plot_render_snapshot(request.clone()).unwrap();
    assert_eq!(result, expected);
    assert_eq!(l.main_paths(), &paths);
    assert_eq!(
        l.main_plot_render_snapshot(request.clone()).unwrap(),
        result
    );
    let domain = [0., 2., 0., 4.];
    let plot = [10., 20., 400., 300.];
    assert_eq!(
        l.main_plot_pick(domain, plot, [10., 245.], 20.).unwrap(),
        paint::pick(&request, domain, plot, [10., 245.], 20.)
    );
    assert_eq!(
        l.main_plot_markers(0, domain, plot, None).unwrap(),
        paint::marker_points(&request, 0, domain, plot, None)
    );
    assert_eq!(
        l.main_plot_path(0, domain, plot, None).unwrap(),
        paint::path_elements(paths[0].iter().copied(), domain, plot)
    );
    let key = l
        .main_plot_screen_key(
            r#"{"opaque":true,"width":400,"height":300,"dpr":1.25}"#,
            false,
        )
        .unwrap();
    assert!(key.is_some());
    let mut screen = json!({"opaque":true,"width":400,"height":300,"dpr":1.25,"_legend_order":[]});
    let first = l
        .main_plot_navigation_frame(screen.clone(), json!(domain), None, false, false)
        .unwrap();
    let repeated = l
        .main_plot_navigation_frame(
            screen.clone(),
            json!(domain),
            Some(first.frame.clone()),
            false,
            true,
        )
        .unwrap();
    assert!(repeated.reuse && !repeated.preproject);
    let inspected = l
        .main_plot_navigation_frame(
            screen.clone(),
            json!(domain),
            Some(first.frame.clone()),
            true,
            true,
        )
        .unwrap();
    assert!(!inspected.reuse && !inspected.preproject);
    let panned = l
        .main_plot_navigation_frame(
            screen.clone(),
            json!([1., 3., 0., 4.]),
            Some(first.frame.clone()),
            false,
            true,
        )
        .unwrap();
    assert!(!panned.reuse && panned.preproject);
    screen["_legend_order"] = json!(["A"]);
    let reordered = l
        .main_plot_navigation_frame(
            screen.clone(),
            json!(domain),
            Some(first.frame.clone()),
            false,
            true,
        )
        .unwrap();
    assert!(!reordered.reuse && !reordered.preproject);
    assert_eq!(reordered.data, first.data);
    let changed = l
        .main_plot_style(
            json!({"plot_type":2,"grid_visible":false}),
            json!([{}]),
            Some(vec!["Renamed".into()]),
        )
        .unwrap();
    assert_eq!(
        changed["result"]["analysis"]["series"][0]["name"],
        "Renamed"
    );
    assert_ne!(
        l.main_plot_screen_key(
            r#"{"opaque":true,"width":400,"height":300,"dpr":1.25}"#,
            false
        )
        .unwrap(),
        key
    );
    let renamed = l
        .main_plot_navigation_frame(
            screen,
            json!(domain),
            Some(reordered.frame.clone()),
            false,
            true,
        )
        .unwrap();
    assert_ne!(renamed.frame, reordered.frame);
    assert_eq!(renamed.data, reordered.data);
    let mut replacement = request.clone();
    replacement["entries"][0]["x"] = json!([]);
    replacement["entries"][0]["y"] = json!([]);
    l.main_plot_render_snapshot(replacement).unwrap();
    assert!(l
        .main_plot_pick(domain, plot, [10., 245.], 100.)
        .unwrap()
        .is_none());
    assert_eq!(
        l.main_plot_snapshot(request.clone()).unwrap(),
        main_plot::prepare(&request).unwrap()
    );
}
