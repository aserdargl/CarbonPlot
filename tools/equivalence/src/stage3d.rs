#![forbid(unsafe_code)]
pub use carbonplot_core::{
    analysis, axes, coordinates, labels, main_plot, paint, picking, scene3d, science, units,
};
#[path = "stage3d_original_layout.rs"]
mod original_layout;
#[path = "stage3d_original_workbook.rs"]
mod original_workbook;
#[path = "stage3d_original_presentation.rs"]
mod presentation;
use carbonplot_core::{layout::LayoutCore, workbook::WorkbookCore};
use serde_json::{json, Value};
fn value(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}
fn same<T: PartialEq + std::fmt::Debug>(a: T, b: T, n: &mut usize) {
    assert_eq!(a, b);
    *n += 1;
}
fn main() {
    let mut n = 0;
    let mut invalid = 0;
    let mut rng = 0x434152424f4e030du64;
    for _ in 0..64 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        let mut a = LayoutCore::new();
        let mut b = original_layout::LayoutCore::new();
        macro_rules! pair { ($method:ident($($arg:expr),*)) => { same(a.$method($($arg),*),b.$method($($arg),*),&mut n) }; }
        pair!(snapshot_json());
        pair!(set_enabled(true));
        pair!(set_grid(2, 2));
        pair!(add_panel());
        pair!(select_panel("plot1"));
        let mut recipe = value(&a.snapshot_json().unwrap())["panels"][0]["recipe"].clone();
        recipe["theme"] = json!("publication");
        recipe["view_bounds"] = json!([0., 10., -2., 20.]);
        recipe["legend_size"] = json!([100. + (rng % 100) as f64, 80.]);
        recipe["manual_series"] = json!([{"id":"a","name":"A","x_source":"shared","x_sheet":"s","y_sheet":"s","x_range":[0,0,1,0],"y_range":[0,1,1,1]}]);
        recipe["disabled_series"] = json!(["A"]);
        recipe["y2_series"] = json!(["A"]);
        pair!(save_active_json(&recipe.to_string()));
        let saved = a.snapshot_json().unwrap();
        for text in ["{".to_owned(), "null".to_owned(), "{}".to_owned()] {
            assert!(a.restore_json(&text).is_err());
            pair!(restore_json(&text));
            pair!(snapshot_json());
            assert_eq!(a.snapshot_json().unwrap(), saved);
            invalid += 1;
        }
        for case in 0..8 {
            let mut bad = value(&saved);
            match case {
                0 => bad["version"] = json!(0),
                1 => bad["active"] = json!("missing"),
                2 => bad["panels"][1]["id"] = json!("plot1"),
                3 => bad["grid"] = json!({"rows":1,"columns":1}),
                4 => bad["panels"][1]["recipe"]["chart_type"] = json!("unknown"),
                5 => bad["panels"][1]["recipe"]["legend_size"] = json!([0., 1.]),
                6 => bad["panels"][1]["recipe"]["view_bounds"] = json!([1., 0., 0., 1.]),
                _ => {
                    bad["panels"][1]["recipe"]["annotations"] =
                        json!({"overlays":[{"kind":"unknown","id":"bad"}]})
                }
            }
            assert!(a.restore_json(&bad.to_string()).is_err(), "case {case}");
            pair!(restore_json(&bad.to_string()));
            assert_eq!(a.snapshot_json().unwrap(), saved);
            invalid += 1;
        }
        pair!(restore_json(&saved));
        assert_eq!(a.snapshot_json().unwrap(), saved);
        let assign = json!({"target":"plot2","indices":[0],"source_definitions":[],"target_definitions":[],"sheet_cells":{"s":[["1","10"],["2","20"]]},"lang":"EN"});
        for indices in [json!([]), json!([99]), json!([0, 0])] {
            let mut bad = assign.clone();
            bad["indices"] = indices;
            bad["target"] = Value::Null;
            assert!(a.assign_series_json(&bad.to_string()).is_err());
            pair!(assign_series_json(&bad.to_string()));
            assert_eq!(a.snapshot_json().unwrap(), saved);
            invalid += 1;
        }
        pair!(assign_series_json(&assign.to_string()));
        let expected = value(&a.snapshot_json().unwrap());
        let batch = json!({"expected":expected,"new_panels":1,"definitions":{},"lang":"EN","sheet_cells":{"s":[["1","10"],["2","20"]]},"assignments":[{"source":"plot2","index":0,"target":"new:0"}]});
        pair!(arrange_series_json(&batch.to_string()));
        pair!(arrange_series_json(&batch.to_string()));
        pair!(swap_panels("plot1", "plot3"));
        pair!(placements());
        pair!(grid_shape());
        pair!(set_rows(0));
        pair!(set_columns(2));
        pair!(remove_panel("plot2"));
        pair!(legend_row_height(10. + (rng % 100) as f64));
        pair!(legend_row_height(f64::NAN));
        pair!(legend_drag_delta([0.3, -0.6], 1.25));
        pair!(legend_size([1000., 1.], [300., 200.], [50., 40.]));
        pair!(legend_keys_json(
            r#"[{"id":"a"},{"id":"a"},{"name":"legacy","x_range":[0,0,1,0]}]"#
        ));
        pair!(legend_order(
            vec!["a".into(), "b".into(), "c".into()],
            vec!["stale".into(), "b".into()],
            Some(vec!["c".into(), "a".into()]),
            rng & 1 == 0
        ));
        pair!(presentation_profile_json("publication"));
        pair!(presentation_profile_json("unknown"));
        let snapshot=json!({"recipe":recipe,"analysis":{"ok":true,"series":[{"name":"A"}],"suggested_x_label":"X","suggested_y_label":"Y"}}).to_string();
        pair!(plot_edit_config_json(&snapshot, "{}"));
        let config =
            json!({"plot_type":rng%20,"grid_visible":true,"x_axis_label":"X","y_axis_label":"Y"})
                .to_string();
        pair!(apply_plot_edit_json(
            &snapshot,
            &config,
            "[{\"opaque\":true}]"
        ));
        pair!(plot_edit_zero_bounds(
            [-1., 10., -3., 10.],
            r#"{"zero_origin":true,"zero_origin_y":true}"#,
            true,
            false,
            false
        ));
        pair!(plot_edit_ticks_json(
            -10.,
            20.,
            0.5 + (rng % 10) as f64,
            (rng % 80) as usize
        ));
        for axis in ["x", "y", "bad"] {
            for range in ["[1,2]", "[2,1]", "[0,10]", "[null,1]"] {
                pair!(plot_edit_range_json(
                    &snapshot,
                    axis,
                    range,
                    "[0,10,0,20]",
                    false
                ));
            }
        }
        let analysis=json!({"ok":true,"kpi":{"point_count":2},"suggested_title":" Stress ","series":[{"raw_y":5}]}).to_string();
        pair!(workspace_snapshot_json(&analysis));
        pair!(workspace_snapshot_json("{}"));
        pair!(set_annotations_json(
            "plot1",
            r#"{"overlays":[],"scan_overlays":[]}"#
        ));
        pair!(set_annotations_json("missing", r#"{}"#));
        for mode in [0, 2, 4, 6, 8, 9, 10, 12, 13, 14, 15] {
            let request=json!({"config":{"plot_type":mode,"axis_tick_digits":2},"entries":[{"id":"raw","name":"A","x":[1.,2.,3.,4.],"y":[0.,null,5.,7.],"style":{"color":"#2563EB","style":1,"width":2,"marker":{"shape":"circle","size":7}}}]}).to_string();
            pair!(main_plot_snapshot_json(&request));
            pair!(main_plot_grid("x", 0., 10., 760., 500.));
            pair!(main_plot_tick_label(0.5, "x"));
            pair!(main_plot_view_json("[25,45]"));
            pair!(main_plot_style_json(
                &json!({"plot_type":mode,"zero_origin":true,"grid_visible":false}).to_string(),
                "[{}]",
                Some(vec!["Renamed".into()])
            ));
            pair!(main_plot_style(
                json!({"plot_type":mode,"grid_visible":true}),
                json!([{}]),
                None
            ));
        }
        pair!(main_plot_snapshot_json("{"));
        pair!(main_plot_screen_key(
            r#"{"opaque":true,"width":760,"height":500,"dpr":1}"#,
            false
        ));
        let bindings=json!({"shared_x":{"sheet":"s","range":[0,0,1,0]},"manual_series":[{"id":"stable","name":"A","x_source":"shared","x_sheet":"s","x_range":[0,0,1,0]}]}).to_string();
        for action in [
            json!({"action":"draft","definition":null}),
            json!({"action":"commit","index":0,"definition":{"name":"Renamed"},"own_x":false}),
            json!({"action":"remove","index":0}),
            json!({"action":"remove","index":9}),
            json!({"action":"shared","binding":{"sheet":"s","range":[0,1,1,1]},"sheet_cells":{"s":[["1","2"],["3","4"]]}}),
        ] {
            pair!(series_bindings_json(&bindings, &action.to_string()));
        }
        let mut wa = WorkbookCore::new();
        let mut wb = original_workbook::WorkbookCore::new();
        for action in [
            json!({"action":"add","name":"Data","cells":[["1",""],[]]}),
            json!({"action":"replace","cells":[["2"]]}),
            json!({"action":"undo"}),
            json!({"action":"redo"}),
            json!({"action":"add","name":"Data"}),
            json!({"action":"rename","id":"sheet1","name":"Inactive"}),
            json!({"action":"select","id":"sheet1"}),
            json!({"action":"spreadsheet","id":"sheet1","cells":[["3"]],"state":{"version":rng%255,"opaque":["=1+2",{"unknown":true}]},"rows":30,"columns":12,"column_widths":[[0,155],[99,200]],"row_heights":[[1,35]]}),
            json!({"action":"dimensions","columns":[[0,180]],"rows":[[0,35]],"row_count":30}),
            json!({"action":"grow","rows":31,"columns":13}),
        ] {
            same(
                wa.apply_json(&action.to_string()),
                wb.apply_json(&action.to_string()),
                &mut n,
            );
        }
        let before = wa.snapshot_json().unwrap();
        let document = value(&before)["document"].clone();
        for case in 0..7 {
            let mut bad = document.clone();
            match case {
                0 => bad["active"] = json!("missing"),
                1 => bad["sheets"][1]["id"] = json!("sheet1"),
                2 => bad["sheets"][1]["name"] = json!("inactive"),
                3 => bad["sheets"][0]["rows"] = json!(0),
                4 => bad["sheets"][0]["columns"] = json!(0),
                5 => bad["unexpected"] = json!(true),
                _ => bad["sheets"] = json!([]),
            }
            assert!(wa.restore_json(&bad.to_string()).is_err());
            same(
                wa.restore_json(&bad.to_string()),
                wb.restore_json(&bad.to_string()),
                &mut n,
            );
            assert_eq!(wa.snapshot_json().unwrap(), before);
            invalid += 1;
        }
        same(
            wa.restore_json(&document.to_string()),
            wb.restore_json(&document.to_string()),
            &mut n,
        );
        assert_eq!(value(&wa.snapshot_json().unwrap())["document"], document);
        for draft in [
            Value::Null,
            json!({"index":0,"name":"draft","x_range":[0,0,2,0]}),
        ] {
            let request=json!({"series":[{"name":"A","x_range":[0,0,2,0],"y_range":[0,1,2,1],"x_sheet":"sheet1","y_sheet":"sheet2"},{"name":"B","x_range":[0,0,2,0],"y_range":[0,1,2,1]},{"x_range":[0,0,2,2]},{"x_range":[2,0,1,0]},{"x_range":[0,0,999,0]},{"x_range":[0,0,2,0],"x_sheet":"missing"}],"draft":draft}).to_string();
            same(
                wa.range_highlights_json(&request),
                wb.range_highlights_json(&request),
                &mut n,
            );
        }
        for id in ["sheet1", "sheet2", "missing"] {
            same(wa.sheet_tab_commands(id), wb.sheet_tab_commands(id), &mut n);
        }
        same(
            wa.apply_json(r#"{"action":"remove","id":"sheet2"}"#),
            wb.apply_json(r#"{"action":"remove","id":"sheet2"}"#),
            &mut n,
        );
        same(
            wa.apply_json(r#"{"action":"remove","id":"sheet1"}"#),
            wb.apply_json(r#"{"action":"remove","id":"sheet1"}"#),
            &mut n,
        );
    }
    println!("PASS: seed=0x434152424f4e030d; {n} result/string comparisons; {invalid} atomic rejection cases; 64 layout/workbook sequences; zero mismatches");
}
