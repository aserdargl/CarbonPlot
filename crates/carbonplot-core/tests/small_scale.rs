//! Results must not depend on the unit prefix or the origin of the data.
use carbonplot_core::{
    axes::compute_axis_plan,
    coordinates::CurveProjection,
    science::compute_science_plan,
    units::{KelvinAffine, UnitResolver},
    Error, Result,
};
use serde_json::{json, Value};

struct NoUnits;
impl UnitResolver for NoUnits {
    fn temperature_affine(&self, unit: &str) -> Result<KelvinAffine> {
        Err(Error::UnknownUnit(unit.into()))
    }
}

const T: [f64; 8] = [0., 1., 2., 3., 4., 5., 6., 7.];
const SMALL: [f64; 4] = [1e-9, 1e-12, 1e-15, 1e-30];

fn series(x: &[f64], y: &[f64]) -> Value {
    json!([{"name": "s", "enabled": true, "points": x.iter().zip(y).enumerate()
        .map(|(i, (x, y))| json!({"col_index": i, "x": x, "y": y})).collect::<Vec<_>>()}])
}

fn fit(mode: &str, x: &[f64], y: &[f64]) -> Value {
    let request = json!({"x_is_numeric": true, "lang": "EN", "fit_mode": mode,
        "series": series(x, y)});
    let plan = compute_science_plan(&request, &NoUnits).unwrap();
    assert_eq!(plan["fits"].as_array().unwrap().len(), 1, "{mode}: {plan}");
    plan["fits"][0].clone()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

#[test]
fn fit_quality_does_not_depend_on_y_magnitude() {
    let noise = [5., 1., 4., 0.5, 6., 2., 3., 1.5];
    let sigmoid = T.map(|t| 1. + 4. / (1. + ((t - 3.2) / 0.7).exp()) + 0.05 * (t * 9.).sin());
    for (mode, y) in [
        ("linear", noise),
        ("poly2", noise),
        ("poly3", noise),
        ("exp", noise),
        ("power", noise),
        ("boltzmann", sigmoid),
    ] {
        let x = T.map(|t| t + 1.);
        let expected = fit(mode, &x, &y);
        for scale in SMALL {
            let actual = fit(mode, &x, &y.map(|v| v * scale));
            let (a, b) = (number(&actual["r2"]), number(&expected["r2"]));
            assert!((a - b).abs() < 1e-6, "{mode} {scale:e}: {a} vs {b}");
            let (a, b) = (number(&actual["rmse"]) / scale, number(&expected["rmse"]));
            assert!((a - b).abs() < 1e-6 * b, "{mode} {scale:e}: {a} vs {b}");
            let text = actual["equation"].as_str().unwrap();
            assert!(!text.contains("= 0·"), "{mode} {scale:e}: {text}");
        }
    }
}

#[test]
fn nonlinear_fits_accept_offset_and_narrow_x() {
    for (origin, step) in [(1e12, 1.), (1e9, 1e-3), (0., 1e-12), (0., 1e-15)] {
        let x = T.map(|t| origin + step * t);
        for (mode, y) in [
            ("poly2", T.map(|t| t * t + 1.)),
            ("poly3", T.map(|t| t * t * t - t)),
            ("exp", T.map(|t| (0.3 * t).exp())),
            (
                "boltzmann",
                T.map(|t| 1. + 4. / (1. + ((t - 3.2) / 0.7).exp())),
            ),
        ] {
            let r2 = number(&fit(mode, &x, &y)["r2"]);
            assert!(r2 > 0.999_999, "{mode} {origin:e} {step:e}: {r2}");
        }
    }
}

#[test]
fn constant_data_and_rounding_noise_stay_degenerate() {
    for value in [4., 4e-15] {
        assert_eq!(number(&fit("linear", &T, &[value; 8])["r2"]), 1.);
    }
    // 0.1 + 0.2 differs from 0.3 in the last bit only.
    let plan = compute_axis_plan(
        &json!({"x_is_numeric": true, "tight_bounds": true,
            "series": series(&[0.3, 0.1 + 0.2], &[0.3, 0.1 + 0.2])}),
        &NoUnits,
    )
    .unwrap();
    for axis in ["x_domain", "y_domain"] {
        assert!(number(&plan[axis][1]) - number(&plan[axis][0]) > 0.1);
    }
}

#[test]
fn small_axes_fill_the_viewport_and_label_their_ticks() {
    for scale in SMALL {
        let v = T.map(|t| t * scale);
        let plan = compute_axis_plan(
            &json!({"x_is_numeric": true, "series": series(&v, &v)}),
            &NoUnits,
        )
        .unwrap();
        let [x0, x1] = [0, 1].map(|i| number(&plan["x_domain"][i]));
        let [y0, y1] = [0, 1].map(|i| number(&plan["y_domain"][i]));
        for span in [x1 - x0, y1 - y0] {
            assert!(
                span >= 7. * scale && span < 9. * scale,
                "{scale:e}: {span:e}"
            );
        }
        for axis in ["x_ticks", "y_ticks"] {
            let ticks = plan[axis].as_array().unwrap();
            assert!(ticks.len() >= 4, "{axis} {scale:e}: {ticks:?}");
            let mut labels: Vec<_> = ticks.iter().map(|t| t["label"].as_str().unwrap()).collect();
            labels.sort_unstable();
            labels.dedup();
            assert_eq!(labels.len(), ticks.len(), "{axis} {scale:e}: {labels:?}");
        }
        let projection = CurveProjection {
            viewport: [0., 100., 100., 100.],
            domain: [x0, x1, y0, y1],
            log_axes: [false; 2],
            reversed: [false; 2],
            y_break: None,
        };
        let [x, y] = projection.project([x1, y1]).unwrap();
        assert!((x - 100.).abs() < 1e-9 && y.abs() < 1e-9);
    }
}

#[test]
fn contour_and_surface_keep_small_relief() {
    let relief = |chart: &str, scale: f64| {
        let matrix: Vec<Vec<f64>> = (0..5)
            .map(|r| (0..5).map(|c| f64::from(r * r + 2 * c) * scale).collect())
            .collect();
        let labels = ["a", "b", "c", "d", "e"];
        let request = json!({"chart_type": chart, "heatmap":
            {"row_labels": labels, "col_labels": labels, "cells": matrix}});
        compute_science_plan(&request, &NoUnits).unwrap()
    };
    let bands = relief("contour", 1.)["contour"]["band_indices"].clone();
    let lines = relief("contour", 1.)["contour"]["lines"]
        .as_array()
        .unwrap()
        .len();
    assert!(lines > 0);
    for scale in SMALL {
        let contour = &relief("contour", scale)["contour"];
        let actual = contour["lines"].as_array().unwrap();
        assert_eq!(actual.len(), lines, "{scale:e}");
        assert!(actual.iter().all(|line| line["label"] != "0"));
        let different = contour["band_indices"]
            .as_array()
            .unwrap()
            .iter()
            .zip(bands.as_array().unwrap())
            .filter(|(a, b)| a != b)
            .count();
        // Band edges may round either way.
        assert!(different <= 25, "{scale:e}: {different}");
        let surface = &relief("surface_3d", scale)["surface_3d"];
        let norms: Vec<_> = surface["vertices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| number(&v["norm_t"]))
            .collect();
        assert!(norms.contains(&0.) && norms.contains(&1.), "{scale:e}");
    }
}
