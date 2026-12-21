use carbonplot_core::{analysis, axes, main_plot, Error};
use carbonplot_core::{units, Result};
use serde_json::{json, Value};

#[path = "../src/test_units.rs"]
mod test_units;
use test_units::TestUnits;

fn request(mode: i32, x: Value, y: Value) -> Value {
    json!({"config":{"plot_type":mode},"entries":[{
        "id":"sample","name":"Sample","x":x,"y":y,
        "style":{"color":"#2563EB","style":1,"width":2,
            "marker":{"shape":"circle","size":7}}
    }]})
}
fn scene(req: &Value) -> Value {
    main_plot::prepare(req).unwrap()["result"].take()
}

// Adapted expectations: D:/MySoftware/Datenburg/tests/test_carbon_plot_all_types.py:94-159,189-223,241-251,352-366
// Source file SHA-256: f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13
// Axes expectations: D:/MySoftware/Datenburg/tests/test_carbon_plot_axes_scales.py:37-235
// Source file SHA-256: 1f6de7eb476f68f7724b6986cbba58c6297586dd6daba60928e94d1f4563812d
#[test]
fn histogram_numpy_auto_counts_and_edges() {
    let cases = [
        (vec![1., 2., 3., 4.], vec![1, 1, 2], vec![1., 2., 3., 4.]),
        (vec![3.; 12], vec![12], vec![2.5, 3.5]),
        (
            vec![1., 2., 3., 100., 200.],
            vec![3, 1, 0, 1],
            vec![1., 50.75, 100.5, 150.25, 200.],
        ),
        (
            (0..37).map(f64::from).collect(),
            vec![6, 5, 5, 5, 5, 5, 6],
            (0..=7).map(|i| 36. / 7. * f64::from(i)).collect(),
        ),
    ];
    for (values, counts, edges) in cases {
        let result = scene(&request(
            6,
            json!((0..values.len()).collect::<Vec<_>>()),
            json!(values),
        ));
        let h = &result["analysis"]["series"][0]["histogram"];
        assert_eq!(h["counts"], json!(counts));
        for (actual, expected) in h["edges"].as_array().unwrap().iter().zip(edges) {
            assert!((actual.as_f64().unwrap() - expected).abs() <= 1e-13 * expected.abs().max(1.));
        }
    }
}

#[test]
fn full_sample_quartiles_outliers_kde_and_source_indices() {
    for mode in [4, 5] {
        let r = scene(&request(
            mode,
            json!([0, 1, 2, 3, 4, 5, 6, 7]),
            json!([100, 2, 1, 3, 4, 5, -100, null]),
        ));
        let d = &r["analysis"]["series"][0]["distribution"];
        assert_eq!(d["count"], 7);
        assert_eq!(
            &d["summary"].as_array().unwrap()[1..4],
            &[json!(1.5), json!(3.), json!(4.5)]
        );
        if mode == 4 {
            assert_eq!(d["outliers"], json!([-100., 100.]));
        } else {
            assert_eq!(d["coordinates"].as_array().unwrap().len(), 100);
        }
        assert!(!r["main_scene"]["fills"].as_array().unwrap().is_empty());
        let points = r["analysis"]["series"][0]["points"].as_array().unwrap();
        assert_eq!(points.len(), 7);
        assert_eq!(points[6]["source_index"], 6);
    }
}

#[test]
fn sample_sd_and_centered_fit_large_origin() {
    let r = scene(&request(9, json!([0, 1, 2, 3]), json!([1, 2, 4, 7])));
    let p = &r["analysis"]["series"][0]["points"][0];
    assert_eq!(p["y"], 3.5);
    assert!((p["sd"].as_f64().unwrap() - (21.0_f64 / 3.).sqrt()).abs() < 1e-12);
    let x: Vec<_> = (0..6).map(|i| 1e12 + f64::from(i)).collect();
    let y: Vec<_> = x.iter().map(|x| (x - 1e12) * 3. + 7.).collect();
    let r = scene(&request(8, json!(x), json!(y)));
    let fit = r["main_scene"]["paths"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["role"] == "fit")
        .unwrap();
    for p in fit["points"].as_array().unwrap() {
        assert!(
            (p[1].as_f64().unwrap() - ((p[0].as_f64().unwrap() - 1e12) * 3. + 7.)).abs() <= 1e-10
        );
    }
}

#[test]
fn gaps_error_segments_and_disjoint_bands() {
    let r = scene(&request(0, json!([0, 1, 2, 3]), json!([1, null, 3, 4])));
    assert_eq!(
        r["main_scene"]["paths"][0]["points"],
        json!([[0., 1.], null, [2., 3.], [3., 4.]])
    );
    let mut req = request(7, json!([1, 2]), json!([10, 20]));
    req["entries"][0]["x_err"] = json!([0.2, 0.3]);
    req["entries"][0]["y_err"] = json!([2, 4]);
    let r = scene(&req);
    let paths: Vec<_> = r["main_scene"]["paths"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["role"] == "error")
        .map(|p| p["points"].clone())
        .collect();
    assert!(paths.contains(&json!([[1., 8.], [1., 12.]])));
    assert!(paths.contains(&json!([[1.7, 20.], [2.3, 20.]])));
    let mut req = request(0, json!([0, 1, 2]), json!([]));
    req["entries"][0]["kind"] = json!("band");
    req["entries"][0]["y_min"] = json!([1, null, 3]);
    req["entries"][0]["y_max"] = json!([2, null, 4]);
    assert_eq!(
        scene(&req)["main_scene"]["fills"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn cached_markers_zero_origin_and_zero_span() {
    let values: Vec<_> = (0..11).collect();
    let mut r = scene(&request(0, json!(values), json!(values)));
    let analysis = r["analysis"].clone();
    r["plot_edit"]["series"][0]["marker"] = json!({"shape":"square","size":8,"count":3});
    main_plot::restyle_markers(&mut r);
    let xs: Vec<_> = r["main_scene"]["markers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["x"].clone())
        .collect();
    assert_eq!(xs, vec![json!(0.), json!(5.), json!(10.)]);
    assert_eq!(r["analysis"], analysis);
    for values in [json!([0., 0.]), json!([-8., -2.]), json!([-1e-14, 200.])] {
        let mut req = request(0, json!([0., 1.]), values.clone());
        req["config"]["zero_origin_y"] = json!(true);
        let mut r = scene(&req);
        let analysis = r["analysis"].clone();
        main_plot::reframe(&mut r).unwrap();
        assert_eq!(r["main_scene"]["bounds"][2], 0.);
        assert!(r["main_scene"]["bounds"][3].as_f64().unwrap() > 0.);
        assert_eq!(r["analysis"], analysis);
        assert_eq!(r["analysis"]["series"][0]["points"][0]["y"], values[0]);
    }
    for power in [0, 9] {
        let (ticks, _) = axes::main_grid_ticks(&json!({}), "y", 0., 1e-8, 800., 500.);
        let labels: Vec<_> = ticks
            .iter()
            .map(|t| axes::main_tick_label(*t, power, 0))
            .collect();
        assert_eq!(ticks[0], 0.);
        assert_eq!(labels.iter().filter(|s| s.as_str() == "0").count(), 1);
        let unique: std::collections::HashSet<_> = labels.iter().collect();
        assert_eq!(unique.len(), labels.len());
        for (tick, label) in ticks.iter().zip(labels) {
            let expected = tick / 10_f64.powi(power);
            assert!((label.parse::<f64>().unwrap() - expected).abs() <= expected.abs() * 0.001);
        }
    }
}

#[test]
fn xyz_measured_wire_edges_and_rotation() {
    let x: Vec<_> = (0..3).flat_map(|_| 0..4).collect();
    let y: Vec<_> = (0..3).flat_map(|y| [y; 4]).collect();
    let z: Vec<_> = x.iter().zip(&y).map(|(x, y)| x * x + 2 * y).collect();
    for mode in [0, 1, 2, 12] {
        let mut req = request(mode, json!(x), json!(y));
        req["entries"][0]["z"] = json!(z);
        let r = scene(&req);
        assert_eq!(r["main_scene"]["kind"], "xyz");
        req["camera"] = json!([25., 45.]);
        let rotated = scene(&req);
        assert_eq!(r["analysis"], rotated["analysis"]);
        assert_ne!(r["main_scene"]["paths"], rotated["main_scene"]["paths"]);
        if mode == 12 {
            let n: usize = r["main_scene"]["paths"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["role"] == "line")
                .map(|p| p["points"].as_array().unwrap().len() - 1)
                .sum();
            assert_eq!(n, 17);
        }
    }
}

#[test]
fn axes_manual_break_invalid_note_y2_and_top_modes() {
    let mut req = json!({"x_is_numeric":true,"x_unit":"K","x_positions":[300.,600.,900.],
        "series":[{"name":"Low","enabled":true,"points":[{"x":300.,"y":10.},{"x":600.,"y":25.},{"x":900.,"y":40.}]},
        {"name":"High","enabled":true,"points":[{"x":300.,"y":10.},{"x":600.,"y":100.},{"x":900.,"y":1000.}]}],
        "y_break_mode":"manual","y_break_start":60.,"y_break_end":500.});
    let p = axes::compute_axis_plan(&req, &TestUnits).unwrap();
    assert_eq!(p["y_break"]["active"], true);
    assert_eq!(p["y_break"]["start"], 60.);
    req["y_break_start"] = json!(900.);
    req["y_break_end"] = json!(500.);
    let p = axes::compute_axis_plan(&req, &TestUnits).unwrap();
    assert_eq!(p["y_break"]["active"], false);
    assert!(!p["y_break"]["note"].as_str().unwrap().is_empty());
    req["y_break_mode"] = json!("none");
    req["y2_series"] = json!(["High"]);
    req["log_y2"] = json!(true);
    req["y2_title"] = json!("Single Dislocation");
    let p = axes::compute_axis_plan(&req, &TestUnits).unwrap();
    assert_eq!(p["use_log_y"], false);
    assert_eq!(p["y2"]["use_log"], true);
    assert_eq!(p["y2"]["label"], "Single Dislocation");
    for mode in ["celsius_kelvin", "arrhenius", "reciprocal", "linear"] {
        req["top_x_mode"] = json!(mode);
        req["top_x_scale"] = json!(2.);
        req["top_x_offset"] = json!(50.);
        let p = axes::compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(p["top_x"]["active"], true);
        assert!(p["top_x"]["ticks"].as_array().unwrap().len() >= 2);
    }
}

#[test]
fn pure_layout_analysis_entry_and_error_types() {
    let r = analysis::carbon_plot_analyze_json(r#"{"cells":[["X","300K","600K"],["A","1","2"]]}"#)
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&r).unwrap()["kpi"]["point_count"],
        2
    );
    assert!(matches!(
        analysis::carbon_plot_analyze_json("{"),
        Err(Error::Analysis(_))
    ));
    assert!(analysis::carbon_plot_analyze_json("{")
        .unwrap_err()
        .to_string()
        .starts_with("Invalid CarbonPlot request JSON: "));
    assert!(matches!(
        main_plot::prepare(&json!({})),
        Err(Error::MainPlot(_))
    ));
    assert_eq!(
        analysis::carbon_plot_parse_text_json("A\tB\n1\t2").unwrap(),
        r#"{"ok":true,"cells":[["A","B"],["1","2"]]}"#
    );
}

#[test]
fn zero_and_nonfinite_extreme_spans() {
    for xyz in [false, true] {
        let mut req = request(0, json!([0., 0.]), json!([0., 0.]));
        if xyz {
            req["entries"][0]["z"] = json!([0., 0.]);
        }
        let r = scene(&req);
        if xyz {
            for pair in r["main_scene"]["limits"].as_array().unwrap() {
                let (lo, hi) = (pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap());
                assert!(lo.is_finite() && hi.is_finite() && hi > lo);
            }
        } else {
            let bounds = r["main_scene"]["bounds"].as_array().unwrap();
            for pair in bounds.as_chunks::<2>().0 {
                let (lo, hi) = (pair[0].as_f64().unwrap(), pair[1].as_f64().unwrap());
                assert!(lo.is_finite() && hi.is_finite() && hi > lo);
            }
        }
        req["entries"][0]["x"] = json!([-1.7e308, 1.7e308]);
        req["entries"][0]["y"] = json!([1., 2.]);
        req["config"]["zero_origin"] = json!(false);
        assert!(main_plot::prepare(&req)
            .unwrap_err()
            .to_string()
            .contains("span"));
    }
}
