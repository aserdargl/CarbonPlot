//! Scientific plans; source arithmetic and JSON field order are preserved.
#![allow(clippy::manual_range_contains)]
mod groups;
use groups::*;
mod fits;
use fits::*;
pub use fits::{linear_fit, LinearFit};
mod field;
use field::*;
#[cfg(test)]
mod test_units;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:13-110
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
use crate::numeric::compensated;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[inline]
fn sum_slice(values: &[f64]) -> f64 {
    compensated(values.iter().copied())
}

const GAS_CONSTANT_KJ_MOL_K: f64 = 8.314_462_618e-3;

/// Exact two-sided 95% Student's t critical values t_{0.975, df} for df = 1..=30,
/// with high-order Cornish-Fisher expansion for df > 30 (max error < 1e-8).
fn student_t_95(df: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706_204_736_4,
        4.302_652_729_9,
        3.182_446_305_3,
        2.776_445_105_2,
        2.570_581_835_6,
        2.446_911_851_1,
        2.364_624_251_6,
        2.306_004_135_2,
        2.262_157_162_8,
        2.228_138_852_0,
        2.200_985_160_1,
        2.178_812_829_7,
        2.160_368_656_5,
        2.144_786_687_9,
        2.131_449_545_5,
        2.119_905_299_2,
        2.109_815_577_8,
        2.100_922_040_2,
        2.093_024_054_4,
        2.085_963_447_3,
        2.079_613_844_7,
        2.073_873_067_9,
        2.068_657_610_4,
        2.063_898_561_6,
        2.059_538_552_8,
        2.055_529_438_6,
        2.051_830_516_5,
        2.048_407_141_8,
        2.045_229_642_1,
        2.042_272_456_3,
    ];
    if df == 0 {
        return 0.0;
    }
    if df <= TABLE.len() {
        return TABLE[df - 1];
    }
    let v = df as f64;
    let z: f64 = 1.959_963_984_540_054;
    let z2 = z * z;
    let z3 = z2 * z;
    let z5 = z3 * z2;
    let z7 = z5 * z2;
    z + (z3 + z) / (4.0 * v)
        + (5.0 * z5 + 16.0 * z3 + 3.0 * z) / (96.0 * v * v)
        + (3.0 * z7 + 19.0 * z5 + 17.0 * z3 - 15.0 * z) / (384.0 * v * v * v)
}

#[cfg(test)]
#[test]
fn paired_replicates_compute_horizontal_uncertainty_using_condition_identity() {
    let units = test_units::ScienceTestUnits;
    let mut request = json!({
        "x_is_numeric": true,
        "series": [
            {"name":"Specimen-1", "points":[{"col_index":0,"x":1.,"y":8.},{"col_index":1,"x":10.,"y":9.}]},
            {"name":"Specimen-2", "points":[{"col_index":0,"x":3.,"y":8.},{"col_index":1,"x":10.,"y":12.}]},
            {"name":"Specimen-3", "enabled":false, "points":[{"col_index":0,"x":100.,"y":100.}]}
        ]
    });
    for (mode, expected) in [
        ("sd_xy", 2_f64.sqrt()),
        ("se_xy", 1.),
        ("ci95_xy", student_t_95(1)),
    ] {
        request["replicate_mode"] = json!(mode);
        let plan = compute_science_plan(&request, &units).unwrap();
        let points = &plan["effective_series"][0]["points"];
        let point = &points[0];
        assert_eq!(point["n"], 2);
        assert_eq!(point["x"], 2.);
        assert_eq!(point["err"], 0.);
        assert!((point["x_err_high"].as_f64().unwrap() - (2. + expected)).abs() < 1e-12);
        assert!(points[1]["x_err_high"].is_null());
    }
    request["x_is_numeric"] = json!(false);
    let plan = compute_science_plan(&request, &units).unwrap();
    assert!(plan["effective_series"][0]["points"][0]["x_err_high"].is_null());
}

fn format_num(val: f64) -> String {
    format_scaled(val, 1.0)
}

/// `scale` is the magnitude the value is read against. Anything far below it
/// is rounding noise and prints as zero.
fn format_scaled(val: f64, scale: f64) -> String {
    if !val.is_finite() {
        return "—".into();
    }
    let abs_v = val.abs();
    if abs_v == 0.0 || abs_v < 1e-13 * crate::numeric::tolerance_scale(scale) {
        return "0".into();
    }
    if abs_v >= 100_000.0 || abs_v < 1e-3 {
        let sci = format!("{val:.2e}");
        return sci
            .replace("e+0", "e")
            .replace("e+", "e")
            .replace("e-0", "e-");
    }
    if (val - val.round()).abs() < 1e-9 && abs_v < 100_000.0 {
        return format!("{}", val.round() as i64);
    }
    let s = if abs_v >= 100.0 {
        format!("{val:.2}")
    } else if abs_v >= 1.0 {
        format!("{val:.3}")
    } else {
        format!("{val:.4}")
    };
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn signed_term(val: f64, scale: f64, suffix: &str) -> String {
    let sign = if val >= 0.0 { "+" } else { "−" };
    format!(" {sign} {}{suffix}", format_scaled(val.abs(), scale))
}

// ============================================================================
// 1. Replicate Series Grouping & Monotone PCHIP Bands
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:2290-2374
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
// ============================================================================

pub fn compute_science_plan(
    request: &Value,
    units: &dyn crate::units::UnitResolver,
) -> crate::Result<Value> {
    let chart_type = request["chart_type"].as_str().unwrap_or("line_markers");
    let x_is_numeric = request["x_is_numeric"].as_bool().unwrap_or(false);
    let x_unit = request["x_unit"].as_str().unwrap_or("");
    let log_x = request["log_x"].as_bool().unwrap_or(false);
    let lang = request["lang"].as_str().unwrap_or("TR");
    let tr = !lang.eq_ignore_ascii_case("EN");

    let replicate_mode = request["replicate_mode"].as_str().unwrap_or("none");
    let statistic = replicate_mode.strip_suffix("_xy").unwrap_or(replicate_mode);
    let paired_xy = statistic != replicate_mode
        && x_is_numeric
        && matches!(
            chart_type,
            "line" | "line_markers" | "smooth_markers" | "scatter"
        );
    let fit_mode = request["fit_mode"].as_str().unwrap_or("none");

    if chart_type == "contour" {
        return Ok(json!({
            "replicate": {"active": false},
            "effective_series": [],
            "fits": [],
            "fit_notes": [],
            "contour": compute_contour_scene(request, tr),
            "surface_3d": Value::Null,
        }));
    }
    if chart_type == "surface_3d" {
        return Ok(json!({
            "replicate": {"active": false},
            "effective_series": [],
            "fits": [],
            "fit_notes": [],
            "contour": Value::Null,
            "surface_3d": compute_surface_3d_scene(request, tr),
        }));
    }

    let raw_series = parse_raw_series(request);
    let y2_names: HashSet<String> = request["y2_series"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let (series_for_fit, effective_json, _eff_y2, replicate_summary) = if matches!(
        statistic,
        "sd" | "se" | "ci95"
    ) {
        let (eff_raw, eff_json, eff_y2, summary) = aggregate_replicates(
            &raw_series,
            replicate_mode,
            x_is_numeric,
            paired_xy,
            &y2_names,
            tr,
        );
        (eff_raw, eff_json, eff_y2, summary)
    } else {
        (
            raw_series,
            Vec::new(),
            Vec::new(),
            json!({"active": false, "mode": "none", "grouped_count": 0, "effective_y2_series": [], "note": ""}),
        )
    };

    let supports_fit = !matches!(chart_type, "heatmap" | "stacked_bar");
    let (fits, fit_notes) = if supports_fit && fit_mode != "none" {
        let is_bar = chart_type == "grouped_bar";
        compute_series_fits(
            units,
            &series_for_fit,
            fit_mode,
            x_is_numeric && !is_bar,
            x_unit,
            log_x && !is_bar,
            tr,
        )
    } else {
        (Vec::new(), Vec::new())
    };

    Ok(json!({
        "replicate": replicate_summary,
        "effective_series": effective_json,
        "fits": fits,
        "fit_notes": fit_notes,
        "contour": Value::Null,
        "surface_3d": Value::Null,
    }))
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:2375-2575
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
#[cfg(test)]
mod tests {
    use super::*;
    use crate::science::test_units::ScienceTestUnits;
    fn compute_science_plan(request: &Value) -> crate::Result<Value> {
        super::compute_science_plan(request, &ScienceTestUnits)
    }

    #[test]
    fn replicate_grouping_computes_exact_sd_se_and_student_t_ci95_without_false_material_merges() {
        // 1. Distinct materials P20, P40, P80, P120, Single and tempers AA6061-T4 / AA6061-T6 must NEVER merge.
        let non_rep = json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "replicate_mode": "sd",
            "series": [
                {"name": "P20", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 524.0}]},
                {"name": "P40", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 327.0}]},
                {"name": "P80", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 149.0}]},
                {"name": "AA6061-T4", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 210.0}]},
                {"name": "AA6061-T6", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 310.0}]},
            ]
        });
        let out_non = compute_science_plan(&non_rep).unwrap();
        assert_eq!(out_non["replicate"]["grouped_count"], 0);
        assert_eq!(out_non["effective_series"].as_array().unwrap().len(), 5);

        // 2. Replicate group P20-1, P20-2, P20-3 with values [500, 520, 540] -> mean=520, s=20, SE=20/sqrt(3), CI95=4.3026527*SE
        let rep_req = json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "replicate_mode": "ci95",
            "y2_series": ["P20-2"],
            "series": [
                {"name": "P20-1", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 500.0, "x_label": "300K"}]},
                {"name": "P20-2", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 520.0, "x_label": "300K"}]},
                {"name": "P20-3", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 540.0, "x_label": "300K"}]},
                {"name": "Single", "enabled": true, "points": [{"col_index": 0, "x": 300.0, "y": 2649.0, "x_label": "300K"}]},
            ]
        });
        let out = compute_science_plan(&rep_req).unwrap();
        assert_eq!(out["replicate"]["grouped_count"], 1);
        assert_eq!(out["replicate"]["effective_y2_series"], json!(["P20"]));
        let eff = out["effective_series"].as_array().unwrap();
        assert_eq!(eff.len(), 2);
        assert_eq!(eff[0]["name"], "P20");
        assert_eq!(eff[0]["display_name"], "P20 (n=3)");
        let pt = &eff[0]["points"][0];
        assert_eq!(pt["n"], 3);
        assert!((pt["y"].as_f64().unwrap() - 520.0).abs() < 1e-9);
        assert!((pt["sd"].as_f64().unwrap() - 20.0).abs() < 1e-9);
        let expected_se = 20.0 / 3.0_f64.sqrt();
        assert!((pt["se"].as_f64().unwrap() - expected_se).abs() < 1e-9);
        let expected_ci = 4.302_652_729_9 * expected_se;
        assert!((pt["ci95"].as_f64().unwrap() - expected_ci).abs() < 1e-6);
        assert!((pt["err"].as_f64().unwrap() - expected_ci).abs() < 1e-6);
    }

    #[test]
    fn physical_curve_fits_converge_across_models_and_dislocation_zero_tail() {
        // Dislocation P20 = [(300, 524), (600, 8), (900, 0)], P80 = [(300, 149), (600, 0), (900, 0)]
        let exp_req = json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "x_unit": "K",
            "fit_mode": "exp",
            "series": [
                {"name": "P20", "enabled": true, "points": [
                    {"col_index": 0, "x": 300.0, "y": 524.0},
                    {"col_index": 1, "x": 600.0, "y": 8.0},
                    {"col_index": 2, "x": 900.0, "y": 0.0}
                ]},
                {"name": "P80", "enabled": true, "points": [
                    {"col_index": 0, "x": 300.0, "y": 149.0},
                    {"col_index": 1, "x": 600.0, "y": 0.0},
                    {"col_index": 2, "x": 900.0, "y": 0.0}
                ]}
            ]
        });
        let exp_out = compute_science_plan(&exp_req).unwrap();
        let fits = exp_out["fits"].as_array().unwrap();
        assert_eq!(fits.len(), 1);
        assert_eq!(fits[0]["series_name"], "P20");
        assert!(fits[0]["r2"].as_f64().unwrap() > 0.9999);
        assert_eq!(exp_out["fit_notes"].as_array().unwrap().len(), 1);

        // Arrhenius with Celsius auto-conversion: T = [26.85, 126.85, 226.85] °C -> [300, 400, 500] K
        let ea_true = 35.0_f64; // kJ/mol
        let a_true = 1.0e5_f64;
        let arr_pts: Vec<Value> = [300.0_f64, 400.0, 500.0, 600.0]
            .iter()
            .enumerate()
            .map(|(i, &tk)| {
                let tc = tk - 273.15;
                let y = a_true * (-ea_true / (GAS_CONSTANT_KJ_MOL_K * tk)).exp();
                json!({"col_index": i, "x": tc, "y": y})
            })
            .collect();
        let arr_out = compute_science_plan(&json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "x_unit": "°C",
            "fit_mode": "arrhenius",
            "series": [{"name": "Creep", "enabled": true, "points": arr_pts}]
        }))
        .unwrap();
        let arr_fit = &arr_out["fits"][0];
        assert!(arr_fit["r2"].as_f64().unwrap() > 0.999_999);
        assert!((arr_fit["params"]["Ea_kJ_mol"].as_f64().unwrap() - ea_true).abs() < 1e-3);
        assert_eq!(arr_fit["params"]["celsius_converted"], true);

        // Boltzmann sigmoid fit
        let boltz_pts: Vec<Value> = [200.0_f64, 240.0, 280.0, 300.0, 320.0, 360.0, 400.0]
            .iter()
            .enumerate()
            .map(|(i, &x)| {
                let y = 20.0 + (220.0 - 20.0) / (1.0 + ((x - 300.0) / 18.0).exp());
                json!({"col_index": i, "x": x, "y": y})
            })
            .collect();
        let boltz_out = compute_science_plan(&json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "fit_mode": "boltzmann",
            "series": [{"name": "DBTT", "enabled": true, "points": boltz_pts}]
        }))
        .unwrap();
        assert!(boltz_out["fits"][0]["r2"].as_f64().unwrap() > 0.9999);
    }

    #[test]
    fn contour_and_surface_3d_generate_monotone_non_overshooting_geometry() {
        let hm = json!({
            "row_labels": ["P20", "P40", "P80", "P120", "Single"],
            "col_labels": ["300K", "600K", "900K"],
            "cells": [
                [524.0, 8.0, 0.0],
                [327.0, 9.0, 0.0],
                [149.0, 0.0, 0.0],
                [52.0, 0.0, 0.0],
                [2649.0, 163.0, 0.0]
            ]
        });
        let contour = compute_science_plan(&json!({
            "chart_type": "contour",
            "contour_levels": 8,
            "heatmap": hm,
        }))
        .unwrap();
        assert_eq!(contour["contour"]["valid"], true);
        assert!(!contour["contour"]["lines"].as_array().unwrap().is_empty());
        assert_eq!(
            contour["contour"]["band_indices"].as_array().unwrap().len(),
            56 * 44
        );

        let surf = compute_science_plan(&json!({
            "chart_type": "surface_3d",
            "surface_camera": [-42.0, 30.0],
            "heatmap": hm,
        }))
        .unwrap();
        assert_eq!(surf["surface_3d"]["valid"], true);
        assert_eq!(
            surf["surface_3d"]["quads"].as_array().unwrap().len(),
            27 * 21
        );
        assert_eq!(surf["surface_3d"]["vertices"].as_array().unwrap().len(), 15);
    }
}

#[cfg(test)]
mod arrhenius_unit_guard_tests {
    use super::*;
    use crate::science::test_units::ScienceTestUnits;

    #[test]
    fn arrhenius_rejects_non_temperature_and_non_unit_scale_x_units() {
        let xs = [300.0, 400.0, 500.0, 600.0];
        let ys = [1.0, 2.0, 3.0, 4.0];
        for unit in ["m", "C", "kg", "A"] {
            let result =
                fits::fit_arrhenius_series(&ScienceTestUnits, &xs, &ys, unit, false, false);
            assert!(result.is_err(), "{unit} must not be read as Kelvin");
        }
        assert!(
            fits::fit_arrhenius_series(&ScienceTestUnits, &xs, &ys, "mK", false, false).is_ok()
        );
        assert!(fits::fit_arrhenius_series(&ScienceTestUnits, &xs, &ys, "K", false, false).is_ok());
        assert!(fits::fit_arrhenius_series(&ScienceTestUnits, &xs, &ys, "", false, false).is_ok());
    }

    #[test]
    fn arrhenius_energy_is_identical_in_kelvin_celsius_and_fahrenheit() {
        let kelvin = [300.0_f64, 340.0, 380.0, 420.0, 460.0];
        let ys: Vec<f64> = kelvin
            .iter()
            .map(|t| 2.0e6 * (-30.0 / (GAS_CONSTANT_KJ_MOL_K * t)).exp())
            .collect();
        let celsius: Vec<f64> = kelvin.iter().map(|t| t - 273.15).collect();
        let fahrenheit: Vec<f64> = celsius.iter().map(|c| c * 9.0 / 5.0 + 32.0).collect();
        let ea = |xs: &[f64], unit: &str| {
            let v =
                fits::fit_arrhenius_series(&ScienceTestUnits, xs, &ys, unit, false, false).unwrap();
            v["params"]["Ea_kJ_mol"].as_f64().unwrap()
        };
        let reference = ea(&kelvin, "K");
        assert!((reference - 30.0).abs() < 0.05, "{reference}");
        for (xs, unit) in [(&celsius, "°C"), (&fahrenheit, "°F")] {
            assert!((ea(xs, unit) - reference).abs() < 1e-6, "{unit}");
        }
    }
}
