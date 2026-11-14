use carbonplot_core::{science::compute_science_plan, units, Error, Result};
use serde_json::{json, Value};
#[path = "../src/science/test_units.rs"]
mod test_units;
use test_units::ScienceTestUnits;
// Adapted pure expectations: D:/MySoftware/Datenburg/tests/test_carbon_plot_science.py:50-289
// SHA-256: 1c76b399bb1ca45a6662c7140fafc870f80ca32508fbbbb8874f87b7b9f9c0f5
// all_types.py SD/large-origin fit/gap/error/band/zero-span ports remain in stage3b.rs.
fn series(name: &str, xs: &[f64], ys: &[f64]) -> Value {
    json!({"name":name,"enabled":true,"points":xs.iter().zip(ys).enumerate().map(|(i,(x,y))|
        json!({"col_index":i,"x":x,"y":y})).collect::<Vec<_>>()})
}
fn plan(r: &Value) -> Value {
    compute_science_plan(r, &ScienceTestUnits).unwrap()
}
#[test]
fn python_replicates_sd_se_ci95_disabled_and_duplicate_names() {
    let xs = [300., 600., 900.];
    let mut req = json!({"x_is_numeric":true,"series":[
        series("P20-1",&xs,&[500.,200.,80.]),series("P20-2",&xs,&[530.,230.,95.]),
        series("P20-3",&xs,&[560.,260.,110.]),series("P40",&xs,&[320.,140.,50.]),
        series("AA6061-T4",&xs,&[240.,120.,45.]),series("AA6061-T6",&xs,&[310.,170.,60.])]});
    for (mode, err) in [
        ("sd", 30.),
        ("se", 30. / 3_f64.sqrt()),
        ("ci95", 4.302652729911275 * 30. / 3_f64.sqrt()),
    ] {
        req["replicate_mode"] = json!(mode);
        let r = plan(&req);
        assert_eq!(r["replicate"]["grouped_count"], 1);
        let names: Vec<_> = r["effective_series"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["P20", "P40", "AA6061-T4", "AA6061-T6"]);
        let p = &r["effective_series"][0]["points"][0];
        assert_eq!(p["n"], 3);
        assert_eq!(p["y"], 530.);
        assert_eq!(p["sd"], 30.);
        assert!((p["err"].as_f64().unwrap() - err).abs() <= err * 1e-6);
    }
    req["series"][2]["enabled"] = json!(false);
    let r = plan(&req);
    assert_eq!(r["effective_series"][0]["points"][0]["y"], 515.);
    assert_eq!(r["effective_series"][0]["points"][0]["n"], 2);
    for i in 0..3 {
        req["series"][i]["enabled"] = json!(false);
    }
    assert_eq!(plan(&req)["effective_series"][0]["enabled"], false);
    let r = plan(
        &json!({"replicate_mode":"sd","series":[series("P20",&xs[..2],&[410.,290.]),series("P20",&xs[..2],&[430.,310.])]}),
    );
    assert_eq!(r["effective_series"][0]["display_name"], "P20 (n=2)");
    assert_eq!(r["effective_series"][0]["points"][0]["y"], 420.);
}
#[test]
fn python_all_seven_models_and_rounded_temperature_measurements() {
    let xs = [1., 2., 3., 4., 5.];
    for (mode, ys) in [
        ("linear", [5., 8., 11., 14., 17.]),
        ("poly2", [3., 9., 19., 33., 51.]),
        ("poly3", [2., 10., 30., 68., 130.]),
        ("power", [2., 8., 18., 32., 50.]),
    ] {
        let r =
            plan(&json!({"x_is_numeric":true,"fit_mode":mode,"series":[series("Test",&xs,&ys)]}));
        assert!(r["fits"][0]["r2"].as_f64().unwrap() > 0.9999);
    }
    let r = plan(&json!({"x_is_numeric":true,"fit_mode":"exp","series":[
        series("P20",&[300.,600.,900.],&[524.,8.,0.]),series("Single",&[300.,600.,900.],&[2649.,163.,0.]),
        series("P80",&[300.,600.,900.],&[149.,0.,0.])]}));
    assert_eq!(r["fits"].as_array().unwrap().len(), 2);
    for f in r["fits"].as_array().unwrap() {
        assert!(f["r2"].as_f64().unwrap() > 0.99);
    }
    assert!(!r["fit_notes"].as_array().unwrap().is_empty());
    let tk = [300_f64, 400., 500., 600.];
    let ys: Vec<f64> = tk
        .iter()
        .map(|t| {
            format!("{:.6}", 1.5e4 * (-25. / (0.008314462618 * t)).exp())
                .parse()
                .unwrap()
        })
        .collect();
    for (unit, xs) in [
        ("K", tk.to_vec()),
        (
            "°C",
            tk.iter()
                .map(|t| format!("{:.2}", t - 273.15).parse().unwrap())
                .collect(),
        ),
    ] {
        let r = plan(
            &json!({"x_is_numeric":true,"x_unit":unit,"fit_mode":"arrhenius","series":[series("Diffusion",&xs,&ys)]}),
        );
        assert!(r["fits"][0]["r2"].as_f64().unwrap() > 0.9999);
        assert!((r["fits"][0]["params"]["Ea_kJ_mol"].as_f64().unwrap() - 25.).abs() < 0.025);
    }
    let xs = [-100_f64, -60., -20., 0., 20., 60., 100.];
    let ys: Vec<f64> = xs
        .iter()
        .map(|x| {
            format!("{:.4}", 20. + 200. / (1. + (-x / 18.).exp()))
                .parse()
                .unwrap()
        })
        .collect();
    let r = plan(
        &json!({"x_is_numeric":true,"fit_mode":"boltzmann","series":[series("Steel",&xs,&ys)]}),
    );
    assert!(r["fits"][0]["r2"].as_f64().unwrap() > 0.999);
}
#[test]
fn python_contour_surface_plan_expectations() {
    let hm = json!({"row_labels":["P20","P40","P80","Single"],"col_labels":["300K","500K","700K","900K"],
        "cells":[[620.,510.,340.,180.],[540.,440.,290.,150.],[430.,350.,220.,110.],[890.,720.,490.,260.]]});
    let r = plan(&json!({"chart_type":"contour","contour_levels":14,"heatmap":hm}));
    assert_eq!(r["contour"]["valid"], true);
    assert_eq!(r["contour"]["levels_count"], 14);
    assert_eq!(r["contour"]["band_edges"].as_array().unwrap().len(), 15);
    let r = plan(&json!({"chart_type":"surface_3d","heatmap":hm}));
    assert_eq!(r["surface_3d"]["valid"], true);
    assert_eq!(r["surface_3d"]["yaw_deg"], -38.);
    assert_eq!(r["surface_3d"]["pitch_deg"], 28.);
    assert_eq!(r["surface_3d"]["vertices"].as_array().unwrap().len(), 16);
}
#[test]
fn resolver_error_text_is_preserved_inside_fit_notes() {
    struct Host;
    impl units::UnitResolver for Host {
        fn temperature_affine(&self, _: &str) -> Result<units::KelvinAffine> {
            Err(Error::Axes("original catalog message".into()))
        }
    }
    let r=compute_science_plan(&json!({"lang":"EN","x_is_numeric":true,"fit_mode":"arrhenius","series":[series("A",&[300.,400.],&[1.,2.])]}),&Host).unwrap();
    assert_eq!(
        r["fit_notes"],
        json!(["A: Arrhenius fit needs a valid temperature X unit: original catalog message."])
    );
}
