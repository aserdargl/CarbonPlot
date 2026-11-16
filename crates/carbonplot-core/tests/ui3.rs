use carbonplot_core::main_plot;
use serde_json::json;

#[test]
fn auto_padding_power_and_manual_reframe() {
    let request = json!({"config":{"plot_type":2,"_carbon_axis_state":{
        "auto_padding":true,"auto_power":true,"y_padding":[10,10],
        "powers":{"x":null,"y":null},"limits":{}}},
        "entries":[{"id":"a","name":"A","x":[0.,0.4],"y":[-123456.,345678.],"style":{}}]});
    let mut result = main_plot::prepare(&request).unwrap()["result"].clone();
    for (actual, expected) in result["main_scene"]["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .zip([-0.02, 0.42, -170369.4, 392591.4])
    {
        assert!((actual.as_f64().unwrap() - expected).abs() < 1e-8);
    }
    assert_eq!(result["main_scene"]["axis_powers"], json!({"x":0,"y":5}));
    result["plot_edit"]["config"]["_carbon_axis_state"]["powers"]["y"] = json!(0);
    result["plot_edit"]["config"]["_carbon_axis_state"]["limits"]["y"] = json!([-2., 3.]);
    main_plot::reframe(&mut result).unwrap();
    assert_eq!(result["main_scene"]["axis_powers"]["y"], 0);
    assert_eq!(result["main_scene"]["bounds"][2], -2.);
    assert_eq!(result["main_scene"]["bounds"][3], 3.);
    for (value, power) in [(0.000123456, -4), (123.456, 0), (12345.678, 4)] {
        result["main_scene"]["raw_bounds"] = json!([0., 0.4, 0., value]);
        result["plot_edit"]["config"]["_carbon_axis_state"]["powers"]["y"] = json!(null);
        main_plot::reframe(&mut result).unwrap();
        assert_eq!(result["main_scene"]["axis_powers"]["y"], power);
    }
}
