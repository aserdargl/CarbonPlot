#![forbid(unsafe_code)]
pub use carbonplot_core::{distribution, numeric, units, Error, Result};
#[path = "original_numeric.rs"]
mod accurate_numeric;
#[path = "stage3b_original_units.rs"]
mod original_units;
#[path = "original_distribution.rs"]
mod plot_distribution;
mod graphcalc_worksheet {
    pub mod units {
        pub(crate) use crate::original_units::temperature_unit_kelvin_affine;
    }
}
#[path = "stage3b_original_analysis.rs"]
mod old_analysis;
#[path = "stage3b_original_axes.rs"]
mod old_axes;
#[path = "stage3b_original_main.rs"]
mod old_main;
#[path = "stage3b_production_analysis.rs"]
#[allow(dead_code)]
mod probe_analysis;
#[path = "stage3b_production_main.rs"]
#[allow(dead_code)]
mod probe_main;
use carbonplot_core::{analysis, axes, main_plot};
use serde_json::{json, Value};

struct CatalogHost;
impl units::UnitResolver for CatalogHost {
    fn temperature_affine(&self, label: &str) -> Result<units::KelvinAffine> {
        let (scale, offset) =
            original_units::temperature_unit_kelvin_affine(label).map_err(Error::Axes)?;
        units::KelvinAffine::new(scale, offset)
    }
}
fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn bits(a: &[f64], b: &[f64]) {
    assert_eq!(
        a.iter().map(|x| x.to_bits()).collect::<Vec<_>>(),
        b.iter().map(|x| x.to_bits()).collect::<Vec<_>>()
    );
}
fn json_bits(a: &Value, b: &Value) {
    assert_eq!(a, b);
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            assert_eq!(a.as_f64().map(f64::to_bits), b.as_f64().map(f64::to_bits))
        }
        (Value::Array(a), Value::Array(b)) => {
            for (a, b) in a.iter().zip(b) {
                json_bits(a, b);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            for (k, a) in a {
                json_bits(a, &b[k]);
            }
        }
        _ => (),
    }
    assert_eq!(a.to_string(), b.to_string());
}
fn outcome(a: std::result::Result<Value, String>, b: Result<Value>) {
    match (a, b) {
        (Ok(a), Ok(b)) => json_bits(&a, &b),
        (Err(a), Err(b)) => assert_eq!(a, b.to_string()),
        (a, b) => panic!("outcome differs: {a:?}, {b:?}"),
    }
}
fn analyze(req: &Value) {
    let input = req.to_string();
    assert_eq!(
        old_analysis::carbon_plot_analyze_json(&input),
        analysis::carbon_plot_analyze_json(&input).map_err(|e| e.to_string())
    );
    assert_eq!(
        old_analysis::raw_probe(&input),
        probe_analysis::raw_probe(&input)
    );
    assert_eq!(
        analysis::carbon_plot_analyze_json(&input),
        probe_analysis::carbon_plot_analyze_json(&input)
    );
}
fn main_case(req: &Value) {
    outcome(old_main::prepare(req), main_plot::prepare(req));
    let old = old_main::prepare_render(req);
    let new = main_plot::prepare_render(req);
    match (old, new) {
        (Ok((a, ap)), Ok((b, bp))) => {
            json_bits(&a, &b);
            assert_eq!(ap.len(), bp.len());
            for (a, b) in ap.iter().zip(&bp) {
                assert_eq!(a.len(), b.len());
                for (a, b) in a.iter().zip(b) {
                    match (a, b) {
                        (Some(a), Some(b)) => bits(a, b),
                        (None, None) => (),
                        _ => panic!("gap changed"),
                    }
                }
            }
        }
        (Err(a), Err(b)) => assert_eq!(a, b.to_string()),
        (a, b) => panic!("render outcome differs: {a:?}, {b:?}"),
    }
    if let (Ok(mut a), Ok(mut b)) = (old_main::prepare(req), main_plot::prepare(req)) {
        for zero in [false, true] {
            for r in [&mut a, &mut b] {
                r["result"]["plot_edit"]["config"]["zero_origin_y"] = json!(zero);
                r["result"]["plot_edit"]["config"]["_carbon_axis_state"] =
                    json!({"y_padding":[20.,10.],"limits":{},"powers":{"y":9}});
                if r["result"]["plot_edit"]["series"][0].is_object() {
                    r["result"]["plot_edit"]["series"][0]["marker"] =
                        json!({"shape":"square","size":8,"count":3});
                }
            }
            old_main::restyle_markers(&mut a["result"]);
            main_plot::restyle_markers(&mut b["result"]);
            old_main::reframe(&mut a["result"]);
            main_plot::reframe(&mut b["result"]);
            json_bits(&a, &b);
        }
        let names = vec!["Renamed".to_string()];
        let (mut ar, mut br) = (req.clone(), req.clone());
        assert_eq!(
            old_main::rename_series(&mut ar, &mut a, &names),
            main_plot::rename_series(&mut br, &mut b, &names).map_err(|e| e.to_string())
        );
        json_bits(&ar, &br);
        json_bits(&a, &b);
    }
    assert_eq!(old_main::axis_titles(req), main_plot::axis_titles(req));
    json_bits(
        &old_main::legend_style(&req["config"]),
        &main_plot::legend_style(&req["config"]),
    );
}
fn main() {
    let mut seed = 0x434152424f4e030bu64;
    let mut axes_cases = 0;
    let mut main_cases = 0;
    let mut analysis_cases = 0;
    for values in [
        vec![],
        vec![-0.0],
        vec![-0.0, 0.0, 0.0],
        vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1.0, 2.0],
        vec![f64::from_bits(1), -f64::from_bits(1), 1e-300],
        vec![-1.7e308, 1.7e308],
    ] {
        let x: Vec<_> = (0..values.len()).map(|i| i as f64).collect();
        assert_eq!(
            old_analysis::pchip_probe(&x, &values, 48),
            probe_analysis::pchip_probe(&x, &values, 48)
        );
        for mode in 0..=12 {
            let req = json!({"config":{"plot_type":mode},"entries":[{"id":"edge","name":"Edge","x":x,"y":values} ]});
            main_case(&req);
            main_cases += 1;
        }
    }
    // Both test hosts use the *compiled original catalog*, including its subtraction rounding.
    for label in [
        "",
        " ",
        "K",
        "kelvin",
        "°C",
        "℃",
        "degC",
        "Celsius",
        "°F",
        "℉",
        "degF",
        "Fahrenheit",
        "m",
        "C",
        "kg",
        "A",
        "unknown",
        "mK",
    ] {
        let a = original_units::temperature_unit_kelvin_affine(label);
        let b = units::UnitResolver::temperature_affine(&CatalogHost, label);
        match (a, b) {
            (Ok((a, b)), Ok(c)) => bits(&[a, b], &[c.scale(), c.offset()]),
            (Err(a), Err(b)) => assert_eq!(a, b.to_string()),
            _ => panic!("catalog mismatch"),
        }
    }
    for round in 0..128 {
        let n = 2 + (next(&mut seed) % 31) as usize;
        let x: Vec<f64> = (0..n)
            .map(|i| {
                if round % 3 == 0 {
                    1e12 + i as f64 * 0.25
                } else {
                    i as f64 + 1.
                }
            })
            .collect();
        let y: Vec<f64> = (0..n)
            .map(|_| match round % 8 {
                0 => f64::from_bits(next(&mut seed)),
                1 => 0.,
                2 => 3.,
                3 => 1e12 + (next(&mut seed) % 100) as f64 * 0.25,
                _ => (next(&mut seed) % 20000) as f64 / 100. - 50.,
            })
            .collect();
        // Histogram raw probe uses finite moderate values to keep source allocation bounded.
        let safe: Vec<f64> = y
            .iter()
            .map(|v| {
                if v.is_finite() && v.abs() < 1e15 {
                    *v
                } else {
                    0.
                }
            })
            .collect();
        assert_eq!(
            old_main::raw_probe(&x, &safe),
            probe_main::raw_probe(&x, &safe)
        );
        assert_eq!(
            old_analysis::pchip_probe(&x, &y, 48),
            probe_analysis::pchip_probe(&x, &y, 48)
        );
        for mode in 0..=12 {
            let mut req = json!({"config":{"plot_type":mode,"error_bars_enabled":round%2==0},"entries":[{"id":"sample","name":"Sample","x":x,"y":y,
                "style":{"marker":{"shape":"circle","size":7}},"x_err":vec![0.2;n],"y_err":vec![2.;n]}]});
            if mode == 12 || round % 11 == 0 {
                req["entries"][0]["z"] = json!(safe);
                req["camera"] = json!([25., 45.]);
            }
            if round % 17 == 0 {
                req["entries"][0]["kind"] = json!("band");
                req["entries"][0]["y_min"] = json!(safe);
                req["entries"][0]["y_max"] = json!(y);
            }
            main_case(&req);
            main_cases += 1;
        }
        let cells: Vec<Vec<String>> = std::iter::once(vec![
            "Material".into(),
            "300K".into(),
            "600K".into(),
            "900K".into(),
        ])
        .chain((0..3).map(|s| {
            vec![
                format!("P{s}"),
                safe[s % n].to_string(),
                safe[(s + 1) % n].to_string(),
                safe[(s + 2) % n].to_string(),
            ]
        }))
        .collect();
        for norm in [
            "raw",
            "row_max_pct",
            "first_pct",
            "total_share_pct",
            "unknown",
        ] {
            let req = json!({"cells":cells,"normalization":norm,"orientation":if round%2==0 {"rows_as_series"} else {"cols_as_series"},"smooth_samples":48,"lang":if round%2==0 {"TR"} else {"EN"},"disabled_series":["P1"]});
            analyze(&req);
            analysis_cases += 1;
        }
        let manual = json!({"cells":cells,"manual_series":[{"name":"A","x_range":[0,1,0,3],"y_range":[1,1,1,3]}]});
        analyze(&manual);
        analysis_cases += 1;
        for unit in [
            "K",
            "°C",
            "degC",
            "℃",
            "°F",
            "Fahrenheit",
            "",
            "m",
            "C",
            "unknown",
            "mK",
        ] {
            let pts: Vec<_> = x
                .iter()
                .zip(&safe)
                .enumerate()
                .map(|(i, (x, y))| json!({"x":x,"y":y,"col_index":i,"err_low":2.,"err_high":3.}))
                .collect();
            let req = json!({"x_is_numeric":round%7!=0,"x_unit":unit,"x_positions":x,"x_categories":["A","B","C"],
                "series":[{"name":"A","enabled":true,"points":pts},{"name":"B","enabled":round%3!=0,"points":pts}],
                "chart_type":(["line_markers","grouped_bar","stacked_bar","area","heatmap"][round%5]),
                "lang":if round%2==0 {"EN"} else {"TR"},"log_x":round%2==0,"log_y":round%3==0,"log_y2":round%2!=0,
                "reverse_x":round%4<2,"reverse_y":round%4>=2,"minor_ticks":true,"log_superscript":true,
                "y2_series":if round%2==0 {json!(["B"])} else {json!([])},"y2_title":"Right Axis",
                "y_break_mode":(["none","auto","manual"][round%3]),"y_break_start":10.,"y_break_end":if round%5==0 {5.} else {30.},
                "top_x_mode":(["celsius_kelvin","arrhenius","reciprocal","linear","none"][round%5]),"top_x_scale":2.,"top_x_offset":50.});
            outcome(
                old_axes::compute_axis_plan(&req),
                axes::compute_axis_plan(&req, &CatalogHost),
            );
            axes_cases += 1;
        }
        let lo = if round % 2 == 0 { 0. } else { -1e-8 };
        let hi = if round % 3 == 0 { 1e-8 } else { 1000. };
        let (a, astep, adiv) = old_axes::nice_ticks_with_step(lo, hi, 6);
        let (b, bstep, bdiv) = axes::nice_ticks_with_step(lo, hi, 6);
        bits(&a, &b);
        bits(&[astep], &[bstep]);
        assert_eq!(adiv, bdiv);
        let config = json!({"x_tick":5.,"grid_proportional":round%2==0,"x_grid_divisions":4,"x_grid_subdivisions":4});
        let (a, am) = old_axes::main_grid_ticks(&config, "x", lo, hi, 800., 500.);
        let (b, bm) = axes::main_grid_ticks(&config, "x", lo, hi, 800., 500.);
        bits(&a, &b);
        bits(&am, &bm);
        for value in [0., -0., 1e-8, 1e12, f64::NAN, f64::INFINITY] {
            assert_eq!(
                old_axes::main_tick_label(value, 9, 3),
                axes::main_tick_label(value, 9, 3)
            );
        }
        assert_eq!(
            old_axes::shared_origin_labels([0., 0., 1., 1.], [0., 0., 1., 1.]),
            axes::shared_origin_labels([0., 0., 1., 1.], [0., 0., 1., 1.])
        );
    }
    for input in ["{", "null", "[]", r#"{"cells":[[1]]}"#] {
        assert_eq!(
            old_analysis::carbon_plot_analyze_json(input),
            analysis::carbon_plot_analyze_json(input).map_err(|e| e.to_string())
        );
    }
    for input in [
        "",
        "A\tB\n1\t2",
        "\"a\tb\"\t\"x\"\"y\"\r\n1\t2",
        "a,b\n1,2",
        "a;b\n1;2",
        "a  b\n1  2",
        "℃\t℉\n-40\t32",
    ] {
        assert_eq!(
            old_analysis::carbon_plot_parse_text_json(input),
            analysis::carbon_plot_parse_text_json(input).map_err(|e| e.to_string())
        );
    }
    for req in [
        json!({}),
        json!({"config":{"plot_type":99}}),
        json!({"config":{"plot_type":0},"entries":[{"x":[1],"y":[]}]}),
        json!({"config":{"plot_type":0},"entries":[{"x":[-1.7e308,1.7e308],"y":[1.,2.]}]}),
    ] {
        main_case(&req);
    }
    println!("PASS: seed=0x434152424f4e030b; {analysis_cases} analysis; {main_cases} main; {axes_cases} axes; 128 raw PCHIP/main/grid rounds + 6 edge datasets; 18 catalog labels; 4 JSON errors; 7 clipboard cases; zero f64-bit/JSON-string/error mismatches");
}
