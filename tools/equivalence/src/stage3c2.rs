#![forbid(unsafe_code)]
pub use carbonplot_core::{numeric, units, Error, Result};
#[path = "original_numeric.rs"]
#[allow(dead_code)]
mod accurate_numeric;
#[path = "stage3b_original_units.rs"]
mod original_units;
mod graphcalc_worksheet {
    pub mod units {
        pub(crate) use crate::original_units::temperature_unit_kelvin_affine;
    }
}
#[path = "stage3c2_original.rs"]
mod original;
#[path = "stage3c2_production.rs"]
mod production_probe;
use carbonplot_core::science;
use serde_json::{json, Value};
struct CatalogHost;
impl units::UnitResolver for CatalogHost {
    fn temperature_affine(&self, unit: &str) -> Result<units::KelvinAffine> {
        let (s, o) = original_units::temperature_unit_kelvin_affine(unit).map_err(Error::Axes)?;
        units::KelvinAffine::new(s, o)
    }
}
fn next(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn check_json(a: &Value, b: &Value) {
    assert_eq!(a.to_string(), b.to_string());
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            assert_eq!(a.as_f64().map(f64::to_bits), b.as_f64().map(f64::to_bits))
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(b) {
                check_json(a, b);
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len());
            for (k, v) in a {
                check_json(v, &b[k]);
            }
        }
        _ => assert_eq!(a, b),
    }
}
fn case(req: &Value) -> usize {
    let a = original::compute_science_plan(req).unwrap();
    let b = science::compute_science_plan(req, &CatalogHost).unwrap();
    let c = production_probe::compute_science_plan(req, &CatalogHost).unwrap();
    check_json(&a, &b);
    check_json(&b, &c);
    a["fit_notes"].as_array().unwrap().len()
}
fn sample(name: &str, xs: &[f64], ys: &[f64], enabled: bool) -> Value {
    json!({"name":name,"enabled":enabled,"points":xs.iter().zip(ys).enumerate().map(|(i,(x,y))|
        json!({"x":x,"y":y,"raw_y":y,"share_pct":*y/100.,"col_index":i,"x_label":format!("{x}")})).collect::<Vec<_>>()})
}
fn raw(xs: &[f64], ys: &[f64], req: &Value) {
    assert_eq!(
        original::raw_probe(xs, ys, req),
        production_probe::raw_probe(xs, ys, req)
    );
}
fn main() {
    let mut seed = 0x434152424f4e3c02;
    let mut cases = 0;
    let mut notes = 0;
    let mut raw_cases = 0;
    for round in 0..96 {
        let n = 2 + (next(&mut seed) % 8) as usize;
        let xs: Vec<_> = (0..n)
            .map(|i| {
                if round % 9 == 0 {
                    1e12 + i as f64 * 0.25
                } else {
                    1. + i as f64 * 100.
                }
            })
            .collect();
        let ys: Vec<_> = (0..n)
            .map(|i| match round % 6 {
                0 => f64::from_bits(next(&mut seed)),
                1 => 0.,
                2 => -0.,
                3 => (next(&mut seed) % 1000) as f64 / 10.,
                4 => ((i as f64) / 4.).exp(),
                _ => 20. + 200. / (1. + (-((i as f64) - 3.)).exp()),
            })
            .collect();
        let mut req = json!({"x_is_numeric":true,"lang":if round%2==0{"TR"}else{"EN"},"log_x":round%3==0,"series":[
            sample("P20-1",&xs,&ys,true),sample("P20-2",&xs,&ys,round%7!=0),sample("P20-3",&xs,&ys,true),
            sample("AA6061-T4",&xs,&ys,true),sample("AA6061-T6",&xs,&ys,true),sample("P40",&xs,&ys,false)],"y2_series":["P20-2"]});
        for unit in ["K", "°C", "°F", "mK", "", "m", "C", "nonsense"] {
            req["x_unit"] = json!(unit);
            for mode in [
                "linear",
                "poly2",
                "poly3",
                "exp",
                "power",
                "arrhenius",
                "boltzmann",
            ] {
                req["fit_mode"] = json!(mode);
                // Rotate all replicate and chart policies across the fixed seed inputs.
                req["replicate_mode"] = json!(["none", "sd", "se", "ci95"][round % 4]);
                req["chart_type"] = json!(
                    [
                        "line_markers",
                        "grouped_bar",
                        "heatmap",
                        "stacked_bar",
                        "line_markers",
                        "line_markers",
                        "line_markers"
                    ][round % 7]
                );
                req["x_is_numeric"] = json!(round % 5 != 0);
                notes += case(&req);
                cases += 1;
            }
        }
        raw(&xs, &ys, &req);
        raw_cases += 1;
    }
    let edges = vec![
        vec![],
        vec![-0.],
        vec![-0., 0.],
        vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY],
        vec![1.],
        vec![f64::from_bits(1), -f64::from_bits(1)],
        vec![-1.7e308, 1.7e308],
        vec![1., f64::NAN, 3., 4.],
    ];
    for ys in edges {
        let xs: Vec<_> = (0..ys.len())
            .map(|i| if i == 0 { -0.0 } else { i as f64 })
            .collect();
        let mut req = json!({"x_is_numeric":true,"series":[sample("Dup",&xs,&ys,true),sample("Dup",&xs,&ys,true)]});
        raw(&xs, &ys, &req);
        raw_cases += 1;
        for mode in [
            "none",
            "linear",
            "poly2",
            "poly3",
            "exp",
            "power",
            "arrhenius",
            "boltzmann",
        ] {
            for rep in ["none", "sd", "se", "ci95"] {
                req["fit_mode"] = json!(mode);
                req["replicate_mode"] = json!(rep);
                notes += case(&req);
                cases += 1;
            }
        }
    }
    // Independent grid generation retains ragged/missing cells and degenerate ranges.
    let mut grids = 0;
    for round in 0..40 {
        let rows = 2 + (next(&mut seed) % 5) as usize;
        let cols = 2 + (next(&mut seed) % 5) as usize;
        let cells: Vec<Vec<Value>> = (0..rows)
            .map(|r| {
                (0..cols)
                    .map(|c| {
                        if round % 8 == 0 || (r + c + round) % 7 == 0 {
                            Value::Null
                        } else {
                            json!(match round % 5 {
                                0 => 0.,
                                1 => -0.,
                                2 => 1.,
                                _ => ((next(&mut seed) % 10000) as f64 - 4000.) / 10.,
                            })
                        }
                    })
                    .collect()
            })
            .collect();
        let mut req = json!({"heatmap":{"row_labels":(0..rows).map(|i|i.to_string()).collect::<Vec<_>>(),"col_labels":(0..cols).map(|i|i.to_string()).collect::<Vec<_>>(),"cells":cells},"surface_camera":[(next(&mut seed)%720)as f64-360.,(next(&mut seed)%170)as f64-85.],"contour_levels":round,"lang":if round%2==0{"EN"}else{"TR"}});
        raw(&[], &[], &req);
        raw_cases += 1;
        for chart in ["contour", "surface_3d"] {
            for log in [false, true] {
                req["chart_type"] = json!(chart);
                req["log_y"] = json!(log);
                notes += case(&req);
                grids += 1;
            }
        }
    }
    for req in [
        Value::Null,
        json!({}),
        json!({"heatmap":{}}),
        json!({"heatmap":{"row_labels":["a"],"col_labels":["b"],"cells":[[0.]]}}),
        json!({"heatmap":{"row_labels":["a","b"],"col_labels":["c","d"],"cells":[[1.],[]]}}),
    ] {
        for chart in ["contour", "surface_3d"] {
            let mut r = if req.is_object() {
                req.clone()
            } else {
                json!({})
            };
            r["chart_type"] = json!(chart);
            case(&r);
            grids += 1;
        }
        case(&req);
        cases += 1;
    }
    println!("PASS: seed=0x434152424f4e3c02; {cases} science plans; {grids} contour/surface plans; {raw_cases} raw probes; {notes} fit-note error groups; zero f64-bit/JSON-string/error-text mismatches");
}
