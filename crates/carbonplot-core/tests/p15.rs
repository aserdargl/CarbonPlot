use carbonplot_core::main_plot;
use serde_json::{json, Value};

fn request(mode: i32, x: Value, y: Value) -> Value {
    json!({"config":{"plot_type":mode},"entries":[{"id":"sample","name":"Sample",
        "x":x,"y":y,"style":{"color":"#2563EB","style":1,"width":2}}]})
}

#[test]
fn main_tight_bounds_include_prepared_error_extents_and_zero_pins() {
    let mut req = request(7, json!([0., 0.4]), json!([0., 0.4]));
    req["entries"][0]["x_err"] = json!([0.1, 0.2]);
    req["entries"][0]["y_err"] = json!([0.2, 0.3]);
    let result = main_plot::prepare(&req).unwrap();
    let scene = &result["result"]["main_scene"];
    assert_eq!(scene["tight_bounds"], true);
    assert_eq!(scene["bounds"], scene["raw_bounds"]);
    assert_eq!(
        scene["bounds"],
        json!([-0.1, 0.6000000000000001, -0.2, 0.7])
    );
    req["config"]["zero_origin"] = json!(true);
    req["config"]["zero_origin_y"] = json!(true);
    assert_eq!(
        main_plot::prepare(&req).unwrap()["result"]["main_scene"]["bounds"],
        json!([0., 0.6000000000000001, 0., 0.7])
    );
}

#[test]
fn cached_reframe_preserves_analysis_and_applies_explicit_padding_and_manual_limits() {
    let req = request(0, json!([0., 0.4]), json!([0., 0.4]));
    let mut result = main_plot::prepare(&req).unwrap()["result"].take();
    let analysis = result["analysis"].clone();
    assert_eq!(result["main_scene"]["bounds"], json!([0., 0.4, 0., 0.4]));
    result["plot_edit"]["config"]["_carbon_axis_state"] =
        json!({"y_padding":[0.,25.],"limits":{"x":[-1.,2.]},"powers":{"x":0,"y":0}});
    main_plot::reframe(&mut result).unwrap();
    assert_eq!(result["main_scene"]["bounds"], json!([-1., 2., 0., 0.5]));
    assert_eq!(result["analysis"], analysis);
}

#[test]
fn initial_and_cached_overflow_fail_and_constant_series_keeps_a_viewing_span() {
    assert!(main_plot::prepare(&request(0, json!([-1e308, 1e308]), json!([0., 0.4]))).is_err());
    let mut result =
        main_plot::prepare(&request(0, json!([1., 1.]), json!([2., 2.]))).unwrap()["result"].take();
    let bounds = &result["main_scene"]["bounds"];
    assert!(bounds[0].as_f64().unwrap() < 1. && bounds[1].as_f64().unwrap() > 1.);
    assert!(bounds[2].as_f64().unwrap() < 2. && bounds[3].as_f64().unwrap() > 2.);
    result["plot_edit"]["config"]["_carbon_axis_state"] = json!({"limits":{"y":[-1e308,1e308]}});
    assert_eq!(
        main_plot::reframe(&mut result).unwrap_err(),
        "CarbonPlot axis span exceeds the finite display range."
    );
}
