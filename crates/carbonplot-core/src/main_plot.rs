// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs:1-223
// Source file SHA-256: 46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf
//! CarbonPlot owns every main-graph numeric scene; no backend substitution.
//! Calculations and geometry are native. Qt only paints and delivers events.
use crate::distribution::{geometry_json, percentile};
use crate::layout::points::XyzSamples;
use crate::numeric::{compensated, mean};
use serde_json::{json, Value};

/// The main CarbonPlot uses its compact legend unless explicitly set to standard.
/// Keep this presentation policy independent of numerical scene preparation.
pub fn legend_style(config: &Value) -> Value {
    json!(if config["legend_style"] == "standard" {
        "standard"
    } else {
        "carbonplot"
    })
}

/// Display names follow retained entry order, never the (possibly duplicate)
/// previous text. Keep source geometry and statistical summaries untouched.
fn rename_series_impl(
    request: &mut Value,
    result: &mut Value,
    names: &[String],
) -> Result<(), String> {
    let count = request["entries"].as_array().map_or(0, Vec::len);
    if names.len() != count
        || result["result"]["analysis"]["series"]
            .as_array()
            .map_or(0, Vec::len)
            != count
    {
        return Err("Legend name count must match retained series".into());
    }
    for (index, name) in names.iter().enumerate() {
        request["entries"][index]["name"] = json!(name);
        result["result"]["analysis"]["series"][index]["name"] = json!(name);
    }
    if result["result"]["analysis"]["x_is_numeric"] == false {
        result["result"]["analysis"]["x_categories"] = json!(names);
    }
    Ok(())
}

fn array(value: &Value) -> Vec<Option<f64>> {
    value
        .as_array()
        .map(|a| {
            a.iter()
                .map(|v| v.as_f64().filter(|v| v.is_finite()))
                .collect()
        })
        .unwrap_or_default()
}
fn pairs(x: &[Option<f64>], y: &[Option<f64>]) -> Vec<Option<[f64; 2]>> {
    x.iter()
        .zip(y)
        .map(|(x, y)| x.zip(*y).map(|(x, y)| [x, y]))
        .collect()
}
fn shifted(value: &Value, offset: f64) -> Vec<Option<[f64; 2]>> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| Some([p[0].as_f64()? + offset, p[1].as_f64()?]))
        .collect()
}

#[derive(Default)]
struct Scene {
    native_paths: Option<MainPaths>,
    paths: Vec<Value>,
    fills: Vec<Value>,
    markers: Vec<Value>,
    hits: Vec<Value>,
    notes: Vec<String>,
    xs: Vec<f64>,
    ys: Vec<f64>,
    categories: Vec<String>,
}
impl Scene {
    fn extend(&mut self, points: &[Option<[f64; 2]>]) {
        for [x, y] in points.iter().flatten() {
            self.xs.push(*x);
            self.ys.push(*y);
        }
    }
    fn path(&mut self, series: usize, points: Vec<Option<[f64; 2]>>, role: &str) {
        self.extend(&points);
        let points = if let Some(paths) = &mut self.native_paths {
            paths.push(points);
            json!([])
        } else {
            json!(points)
        };
        self.paths
            .push(json!({"series": series, "points": points, "role": role}));
    }
    fn fill(&mut self, series: usize, points: Vec<Option<[f64; 2]>>, alpha: f64) {
        self.extend(&points);
        self.fills
            .push(json!({"series": series, "points": points, "alpha": alpha}));
    }
    fn bar(&mut self, s: usize, x: f64, y: f64, width: f64) {
        let points = vec![
            Some([x - width / 2., 0.]),
            Some([x + width / 2., 0.]),
            Some([x + width / 2., y]),
            Some([x - width / 2., y]),
            Some([x - width / 2., 0.]),
        ];
        self.fill(s, points, 0.8);
        self.hits
            .push(json!({"series": s, "x": x, "y": y, "kind": "bar", "width": width}));
    }
    fn error(&mut self, s: usize, x: f64, y: f64, xe: Option<f64>, ye: Option<f64>) {
        if let Some(e) = xe.filter(|e| *e >= 0.) {
            self.path(s, vec![Some([x - e, y]), Some([x + e, y])], "error");
            self.markers
                .push(json!({"series": s,"x": x-e,"y": y,"symbol":"cap_y"}));
            self.markers
                .push(json!({"series": s,"x": x+e,"y": y,"symbol":"cap_y"}));
        }
        if let Some(e) = ye.filter(|e| *e >= 0.) {
            self.path(s, vec![Some([x, y - e]), Some([x, y + e])], "error");
            self.markers
                .push(json!({"series": s,"x": x,"y": y-e,"symbol":"cap_x"}));
            self.markers
                .push(json!({"series": s,"x": x,"y": y+e,"symbol":"cap_x"}));
        }
    }
}
fn padded(values: &[f64], zero: bool) -> [f64; 2] {
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    padded_range([low, high], zero)
}

fn padded_range([mut low, mut high]: [f64; 2], zero: bool) -> [f64; 2] {
    if !low.is_finite() {
        return [0., 1.];
    }
    if zero {
        // Match the shared Zero Origin contract: pin the visible lower bound,
        // rather than merely including zero alongside negative observations.
        low = 0.;
        if high <= 0. {
            high = 1.;
        }
    }
    let span = if high > low {
        high - low
    } else {
        low.abs().max(1.)
    };
    let pad = span * 0.05;
    [
        if zero && low == 0. { 0. } else { low - pad },
        if zero && high == 0. { 0. } else { high + pad },
    ]
}

fn tight_bounds(values: &[f64], zero: bool) -> [f64; 2] {
    let low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if !low.is_finite() || !high.is_finite() || low == high {
        return padded(values, zero);
    }
    if zero {
        [0., if high > 0. { high } else { 1. }]
    } else {
        [low, high]
    }
}
fn histogram(values: &[f64]) -> (Vec<f64>, Vec<usize>) {
    if values.is_empty() {
        return (vec![], vec![]);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (mut lo, mut hi) = (sorted[0], sorted[sorted.len() - 1]);
    let spread = hi - lo;
    let bins = if spread == 0. {
        lo -= 0.5;
        hi += 0.5;
        1
    } else {
        let n = values.len() as f64;
        let sturges = spread / (n.log2() + 1.);
        let fd = 2. * (percentile(&sorted, 0.75) - percentile(&sorted, 0.25)) / n.cbrt();
        let width = if fd > 0. { sturges.min(fd) } else { sturges };
        (spread / width).ceil().max(1.) as usize
    };
    // Same auto-bin policy as NumPy. Excessive requests fail explicitly rather
    // than silently changing bin counts or allocating unbounded geometry.
    if bins > 1_000_000 {
        return (vec![], vec![]);
    }
    let edges: Vec<_> = (0..=bins)
        .map(|i| lo + (hi - lo) * i as f64 / bins as f64)
        .collect();
    let mut counts = vec![0; bins];
    for value in values {
        let i = edges
            .partition_point(|e| e <= value)
            .saturating_sub(1)
            .min(bins - 1);
        counts[i] += 1;
    }
    (edges, counts)
}
fn fit(x: &[f64], y: &[f64]) -> Option<Vec<Option<[f64; 2]>>> {
    if x.len() < 2 {
        return None;
    }
    let (xo, yo) = (x[0], y[0]);
    let dx: Vec<_> = x.iter().map(|v| v - xo).collect();
    let dy: Vec<_> = y.iter().map(|v| v - yo).collect();
    let sx = dx.iter().fold(0_f64, |a, b| a.max(b.abs()));
    let sy = dy.iter().fold(1_f64, |a, b| a.max(b.abs()));
    if !sx.is_finite() || !sy.is_finite() {
        return None;
    }
    let lo = x.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if sx == 0. {
        return Some(vec![
            Some([lo, mean(y.iter().copied())]),
            Some([hi, mean(y.iter().copied())]),
        ]);
    }
    let xx: Vec<_> = dx.iter().map(|v| v / sx).collect();
    let yy: Vec<_> = dy.iter().map(|v| v / sy).collect();
    let (mx, my) = (mean(xx.iter().copied()), mean(yy.iter().copied()));
    let slope = compensated(xx.iter().zip(&yy).map(|(x, y)| (x - mx) * (y - my)))
        / compensated(xx.iter().map(|x| (x - mx).powi(2)));
    Some(
        (0..100)
            .map(|i| {
                let x = crate::numeric::lerp(lo, hi, i as f64 / 99.);
                Some([x, yo + sy * (my + slope * ((x - xo) / sx - mx))])
            })
            .collect(),
    )
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs:224-533
// Source file SHA-256: 46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf
fn prepare_impl(request: &Value) -> Result<Value, String> {
    prepare_scene(request, false, false, &mut Vec::new())
}

pub type MainPaths = Vec<Vec<Option<[f64; 2]>>>;

/// Prepare an already validated, finite, strictly X-ordered line.
pub(crate) fn prepare_ordered_line(request: &Value, points: &[[f64; 2]]) -> Result<Value, String> {
    let config = &request["config"];
    let entry = &request["entries"][0];
    let [first_x, first_y] = points[0];
    let x = [first_x, points[points.len() - 1][0]];
    let y = points
        .iter()
        .fold([first_y, first_y], |[low, high], &[_, value]| {
            [low.min(value), high.max(value)]
        });
    let xr = tight_bounds(&x, config["zero_origin"] == true);
    let yr = tight_bounds(&y, config["zero_origin_y"] == true);
    if !(xr[1] - xr[0]).is_finite() || !(yr[1] - yr[0]).is_finite() {
        return Err("CarbonPlot axis span exceeds the finite display range.".into());
    }
    let series = json!({
        "id": entry["id"], "name": entry["name"], "enabled": true,
        "points": [{"x": first_x, "y": first_y, "raw_y": first_y, "source_index": 0,
                    "row_identity": entry["indices"][0], "col_index": 0, "x_label": first_x.to_string()}]
    });
    snapshot(
        request,
        vec![series],
        vec![entry["style"].clone()],
        points.len(),
        vec![],
        json!({
            "kind":"cartesian", "tight_bounds":true, "native_points":true,
            "paths":[{"series":0,"points":[],"role":"line"}], "fills":[], "markers":[], "hits":[],
            "bounds":[xr[0],xr[1],yr[0],yr[1]], "raw_bounds":[x[0],x[1],y[0],y[1]], "notes":[]
        }),
    )
}

/// Rendering keeps full source arrays/geometry in Rust. Point metadata is only
/// materialized by the full public snapshot API or by an actual point pick.
fn prepare_render_impl(request: &Value) -> Result<(Value, MainPaths), String> {
    let mode = request["config"]["plot_type"].as_i64().unwrap_or(-1);
    let compact = matches!(mode, 0 | 1 | 2 | 8)
        && request["config"]["error_bars_enabled"] != true
        && request["entries"].as_array().is_some_and(|entries| {
            entries.iter().all(|entry| {
                !entry["z"].is_array()
                    && entry["force_error_bars"] != true
                    && matches!(entry["kind"].as_str(), None | Some("series"))
            })
        });
    let mut paths = Vec::new();
    let value = prepare_scene(request, compact, request["retain_xyz"] == true, &mut paths)?;
    Ok((value, paths))
}

fn prepare_scene(
    request: &Value,
    compact: bool,
    retain_xyz: bool,
    retained_paths: &mut MainPaths,
) -> Result<Value, String> {
    let config = &request["config"];
    let mode = config["plot_type"].as_i64().unwrap_or(-1);
    if !(0..=12).contains(&mode) {
        return Err(format!("Unknown CarbonPlot main chart type: {mode}"));
    }
    let entries = request["entries"]
        .as_array()
        .ok_or("Expected main graph series")?;
    if mode == 11 {
        let map = request["map_scene"].clone();
        return snapshot(
            request,
            vec![],
            vec![],
            1,
            vec![],
            json!({"kind":"map","map":map,"bounds":[-180.,180.,-90.,90.],"notes":[]}),
        );
    }
    let is_3d = mode == 12 || entries.iter().any(|e| e["z"].is_array());
    if is_3d {
        return prepare_xyz(request, retain_xyz);
    }
    let mut scene = Scene {
        native_paths: compact.then(Vec::new),
        ..Scene::default()
    };
    let mut series = Vec::new();
    let mut styles = Vec::new();
    let mut count = 0;
    let category = matches!(mode, 4 | 5 | 9 | 10);
    for (s, entry) in entries.iter().enumerate() {
        let kind = entry["kind"].as_str().unwrap_or("series");
        let summary = matches!(mode, 4 | 5 | 6 | 9 | 10) && kind != "band";
        let x = if summary {
            Vec::new()
        } else {
            array(&entry["x"])
        };
        let y = array(&entry["y"]);
        if entry["x"].as_array().map_or(0, Vec::len) != y.len() && kind != "band" {
            return Err("Main graph XY lengths differ".into());
        }
        let source = pairs(&x, &y);
        let numeric_count = y.iter().flatten().count();
        let numeric: Vec<f64> = if summary {
            y.iter().flatten().copied().collect()
        } else {
            Vec::new()
        };
        // Summary charts replace XY inspection points entirely. Do not allocate
        // millions of objects which would immediately be discarded below.
        let mut points: Vec<Value> = if matches!(mode, 4 | 5 | 6 | 9 | 10) && kind != "band" {
            Vec::new()
        } else {
            source.iter().enumerate().filter_map(|(i,p)|p.map(|[x,y]|json!({"x":x,"y":y,"raw_y":y,"source_index":i,"row_identity":entry["indices"][i],"col_index":i,"x_label":x.to_string()})))
                .take(if compact { 1 } else { usize::MAX }).collect()
        };
        count += numeric_count;
        let style = &entry["style"];
        styles.push(style.clone());
        if category {
            scene
                .categories
                .push(entry["name"].as_str().unwrap_or("").into());
        }
        let excluded = y.len() - numeric_count;
        if excluded > 0 {
            scene.notes.push(format!("{}: {excluded} non-finite observations excluded from summaries; line gaps retained.",entry["name"].as_str().unwrap_or("Series")));
        }
        if kind == "band" {
            let lower = pairs(&x, &array(&entry["y_min"]));
            let upper = pairs(&x, &array(&entry["y_max"]));
            count += lower
                .iter()
                .zip(&upper)
                .filter(|(a, b)| a.is_some() && b.is_some())
                .count();
            let mut run = Vec::new();
            for (a, b) in lower
                .iter()
                .zip(&upper)
                .chain(std::iter::once((&None, &None)))
            {
                if let (Some(a), Some(b)) = (a, b) {
                    run.push((*a, *b));
                } else if !run.is_empty() {
                    let polygon = run
                        .iter()
                        .map(|p| Some(p.0))
                        .chain(run.iter().rev().map(|p| Some(p.1)))
                        .collect();
                    scene.fill(s, polygon, 0.2);
                    run.clear();
                }
            }
        } else if matches!(mode, 4 | 5) {
            let geometry =
                geometry_json(&numeric, mode == 5, entries.len()).map_err(|e| e.to_string())?;
            let outline = shifted(&geometry["outline"], s as f64);
            scene.fill(s, outline.clone(), if mode == 5 { 0.45 } else { 0.55 });
            scene.path(s, outline, "body");
            scene.path(s, shifted(&geometry["segments"], s as f64), "body");
            if mode == 4 {
                for outlier in array(&geometry["outliers"]).into_iter().flatten() {
                    scene
                        .markers
                        .push(json!({"series":s,"x":s as f64,"y":outlier,"symbol":"outlier"}));
                }
            }
            points = y
                .iter()
                .enumerate()
                .filter_map(|(i, y)| {
                    y.map(|y| json!({"x":s,"y":y,"raw_y":y,"source_index":i,"col_index":s}))
                })
                .collect();
            for point in &points {
                scene.hits.push(json!({"series":s,"x":point["x"],"y":point["y"],"source_index":point["source_index"],"kind":"point"}));
            }
            scene.extend(
                &numeric
                    .iter()
                    .map(|y| Some([s as f64, *y]))
                    .collect::<Vec<_>>(),
            );
            series.push(json!({"id":entry["id"],"name":entry["name"],"enabled":true,"points":points,"distribution":geometry}));
            continue;
        } else if mode == 6 {
            let (edges, counts) = histogram(&numeric);
            points.clear();
            if !numeric.is_empty() && counts.is_empty() {
                return Err("Histogram auto-bin count exceeds the safe geometry limit".into());
            }
            for i in 0..counts.len() {
                let x = (edges[i] + edges[i + 1]) * 0.5;
                let y = counts[i] as f64;
                scene.bar(s, x, y, (edges[i + 1] - edges[i]) * 0.9);
                points.push(
                    json!({"x":x,"y":y,"raw_y":y,"bin":[edges[i],edges[i+1]],"source_index":i}),
                );
            }
            series.push(json!({"id":entry["id"],"name":entry["name"],"enabled":true,"points":points,"histogram":{"edges":edges,"counts":counts}}));
            continue;
        } else if matches!(mode, 9 | 10) {
            if !numeric.is_empty() {
                let m = mean(numeric.iter().copied());
                let sd = if numeric.len() > 1 {
                    (compensated(numeric.iter().map(|v| (v - m).powi(2)))
                        / (numeric.len() - 1) as f64)
                        .sqrt()
                } else {
                    0.
                };
                scene.bar(s, s as f64, m, 0.75);
                if mode == 9 {
                    scene.error(s, s as f64, m, None, Some(sd));
                }
                points =
                    vec![json!({"x":s,"y":m,"raw_y":m,"sd":sd,"source_index":0,"col_index":s})];
            } else {
                points.clear();
            }
        } else if mode == 3 {
            let mut sorted: Vec<_> = x.iter().flatten().copied().collect();
            sorted.sort_by(f64::total_cmp);
            sorted.dedup();
            let spacing = sorted
                .windows(2)
                .map(|p| p[1] - p[0])
                .filter(|v| *v > 0.)
                .fold(f64::INFINITY, f64::min);
            let width = if spacing.is_finite() {
                (spacing * 0.75).max(0.01)
            } else {
                0.8
            };
            for [x, y] in source.iter().flatten() {
                scene.bar(s, *x, *y, width);
            }
        } else {
            if matches!(mode, 0 | 2 | 7) && kind != "error" {
                scene.path(s, source.clone(), "line");
            }
            if mode == 8 {
                let xy: Vec<_> = source.iter().flatten().copied().collect();
                let xx: Vec<_> = xy.iter().map(|p| p[0]).collect();
                let yy: Vec<_> = xy.iter().map(|p| p[1]).collect();
                if let Some(line) = fit(&xx, &yy) {
                    scene.path(s, line, "fit");
                }
                if xx.first().is_some_and(|v| xx.iter().all(|x| x == v)) {
                    scene
                        .notes
                        .push("Linear fit has constant X; slope is not identifiable.".into());
                }
            }
            let marker = style["marker"]["shape"].as_str().unwrap_or("none");
            let draw_markers = matches!(mode, 1 | 2 | 8) || marker != "none";
            let desired = style["marker"]["count"].as_u64().unwrap_or(120).max(1) as usize;
            for (i, p) in source.iter().enumerate() {
                if let Some([x, y]) = p {
                    scene.xs.push(*x);
                    scene.ys.push(*y);
                    if !compact
                        && draw_markers
                        && (mode == 1
                            || mode == 8
                            || marker == "none"
                            || desired >= source.len()
                            || i == 0
                            || i == source.len() - 1
                            || (i * desired / source.len()) != ((i - 1) * desired / source.len()))
                    {
                        scene.markers.push(json!({"series":s,"x":x,"y":y,"symbol":if marker=="none"{"circle"}else{marker},"source_index":i}));
                    }
                }
            }
            if mode == 7
                || kind == "error"
                || entry["force_error_bars"] == true
                || config["error_bars_enabled"] == true
            {
                let xe = array(&entry["x_err"]);
                let ye = array(&entry["y_err"]);
                for (i, p) in source.iter().enumerate() {
                    if let Some([x, y]) = p {
                        scene.error(
                            s,
                            *x,
                            *y,
                            if config["error_bar_direction"] == "y" {
                                None
                            } else {
                                xe.get(i).copied().flatten()
                            },
                            if config["error_bar_direction"] == "x" {
                                None
                            } else {
                                ye.get(i).copied().flatten()
                            },
                        );
                    }
                }
            }
        }
        for point in points.iter().filter(|_| !compact) {
            scene.hits.push(json!({"series":s,"x":point["x"],"y":point["y"],"source_index":point["source_index"],"kind":"point"}));
        }
        series.push(json!({"id":entry["id"],"name":entry["name"],"enabled":true,"points":points}));
    }
    let xr = if category {
        [-0.5, (entries.len() as f64 - 0.5).max(0.5)]
    } else {
        tight_bounds(&scene.xs, config["zero_origin"] == true)
    };
    let yr = tight_bounds(&scene.ys, config["zero_origin_y"] == true);
    if xr.iter().chain(&yr).any(|value| !value.is_finite())
        || !(xr[1] - xr[0]).is_finite()
        || !(yr[1] - yr[0]).is_finite()
    {
        return Err("CarbonPlot axis span exceeds the finite display range.".into());
    }
    let raw = [
        scene.xs.iter().copied().fold(f64::INFINITY, f64::min),
        scene.xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        scene.ys.iter().copied().fold(f64::INFINITY, f64::min),
        scene.ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    ];
    retained_paths.extend(scene.native_paths.take().unwrap_or_default());
    let value = json!({"kind":"cartesian","tight_bounds":true,"paths":scene.paths,"fills":scene.fills,"markers":scene.markers,"hits":scene.hits,"bounds":[xr[0],xr[1],yr[0],yr[1]],"raw_bounds":raw,"notes":scene.notes});
    let mut result = snapshot(request, series, styles, count, scene.categories, value)?;
    if compact {
        result["result"]["main_scene"]["native_points"] = Value::Bool(true);
        // The first point remains as a nonempty series/marker descriptor.
        // Full marker coordinates come from retained raw arrays, never sampling.
        let mut descriptors = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let shape = entry["style"]["marker"]["shape"].as_str().unwrap_or("none");
            if matches!(mode, 1 | 2 | 8) || shape != "none" {
                if let Some(point) = result["result"]["analysis"]["series"][index]["points"]
                    .as_array()
                    .and_then(|v| v.first())
                {
                    descriptors.push(json!({"series":index,"x":point["x"],"y":point["y"],"symbol":if shape=="none"{"circle"}else{shape},"source_index":point["source_index"]}));
                }
            }
        }
        result["result"]["main_scene"]["markers"] = Value::Array(descriptors);
    }
    Ok(result)
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs:534-765
// Source file SHA-256: 46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf
fn snapshot(
    request: &Value,
    series: Vec<Value>,
    styles: Vec<Value>,
    count: usize,
    categories: Vec<String>,
    mut scene: Value,
) -> Result<Value, String> {
    let config = &request["config"];
    let (x_title, y_title) = axis_titles(request);
    if crate::view_transform::ViewTransform::from_config(config).active() {
        scene["view_transform"] = Value::Bool(true);
    }
    scene["legend_style"] = legend_style(config);
    scene["axis_powers"] = request.get("axis_powers").cloned().unwrap_or(json!({}));
    scene["auto_bounds"] = scene["bounds"].clone();
    scene["manual_limits"] = request["axis_limits"].clone();
    if scene["kind"] == "cartesian" {
        for (axis, offset) in [("x", 0), ("y", 2)] {
            if let Some(limits) = request["axis_limits"][axis].as_array() {
                if limits.len() == 2
                    && limits[0]
                        .as_f64()
                        .zip(limits[1].as_f64())
                        .is_some_and(|(a, b)| a.is_finite() && b.is_finite() && a < b)
                {
                    scene["bounds"][offset] = limits[0].clone();
                    scene["bounds"][offset + 1] = limits[1].clone();
                }
            }
        }
    }
    let mut result = json!({"supported":true,"result":{
        "recipe":{"chart_type":"line_markers","palette":"carbon_vivid","theme":"ivory","log_y":false,"show_labels":false,"show_grid":config["grid_visible"],"x_title":x_title,"y_title":y_title,"view_bounds":null},
        "analysis":{"ok":true,"empty":count==0,"message":request["empty_message"],"suggested_title":request["title"],"series":series,"x_is_numeric":categories.is_empty(),"x_categories":categories,"x_positions":[],"kpi":{"point_count":count}},
        "plot_edit":{"config":config,"series":styles},"main_scene":scene
    }});
    restyle_markers(&mut result["result"]);
    reframe(&mut result["result"])?;
    Ok(result)
}

/// Resolve generic captions from source column labels, retaining explicit names.
/// Histogram coordinates are observed Y values and dimensionless counts.
pub fn axis_titles(request: &Value) -> (Value, Value) {
    let config = &request["config"];
    let (mut x, mut y) = (
        config["x_axis_label"].clone(),
        config["y_axis_label"].clone(),
    );
    if config["plot_type"] == 6 {
        let entry = &request["entries"][0];
        if x == entry["x_label"] || matches!(x.as_str(), Some("X Axis" | "X" | "X Ekseni")) {
            x = entry
                .get("y_label")
                .filter(|v| v.is_string())
                .cloned()
                .unwrap_or(y.clone());
        }
        if y == entry["y_label"] || matches!(y.as_str(), Some("Y Axis" | "Y" | "Y Ekseni")) {
            y = json!(if request["language"] == "TR" {
                "Frekans"
            } else {
                "Count"
            });
        }
    } else {
        let entry = &request["entries"][0];
        for (caption, key, defaults) in [
            (&mut x, "x_label", ["X Axis", "X", "X Ekseni"]),
            (&mut y, "y_label", ["Y Axis", "Y", "Y Ekseni"]),
        ] {
            if caption
                .as_str()
                .is_none_or(|text| text.trim().is_empty() || defaults.contains(&text.trim()))
            {
                if let Some(label) = entry[key]
                    .as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    *caption = json!(label);
                }
            }
        }
    }
    crate::view_transform::ViewTransform::from_config(config).titles(
        x,
        y,
        request["language"] == "TR",
    )
}

/// Marker styles use cached projected/source points, without rerunning statistics.
pub fn restyle_markers(result: &mut Value) {
    let mode = result["plot_edit"]["config"]["plot_type"]
        .as_i64()
        .unwrap_or(0);
    let xyz = result["main_scene"]["kind"] == "xyz";
    if !matches!(mode, 0 | 1 | 2 | 7 | 8) && !xyz {
        return;
    }
    let hits = result["main_scene"]["hits"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut markers: Vec<Value> = result["main_scene"]["markers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| matches!(m["symbol"].as_str(), Some("cap_x" | "cap_y" | "outlier")))
        .cloned()
        .collect();
    let styles = &result["plot_edit"]["series"];
    if !matches!(mode, 1 | 2 | 8)
        && styles.as_array().is_none_or(|styles| {
            styles
                .iter()
                .all(|style| matches!(style["marker"]["shape"].as_str(), None | Some("none")))
        })
    {
        result["main_scene"]["markers"] = json!(markers);
        return;
    }
    let mut counts = std::collections::HashMap::<usize, usize>::new();
    for hit in hits {
        if hit["kind"] == "point" {
            *counts
                .entry(hit["series"].as_u64().unwrap_or(0) as usize)
                .or_default() += 1;
        }
    }
    let mut ordinals = std::collections::HashMap::<usize, usize>::new();
    let mut selected_indices = std::collections::HashMap::new();
    for (series, count) in &counts {
        let selected = styles[*series]["marker"]["count"]
            .as_u64()
            .unwrap_or(120)
            .max(1) as usize;
        if selected < *count {
            let indices: std::collections::HashSet<usize> = if selected == 1 {
                [count / 2].into_iter().collect()
            } else {
                (0..selected)
                    .map(|i| {
                        ((count - 1) as f64 * i as f64 / (selected - 1) as f64).round_ties_even()
                            as usize
                    })
                    .collect()
            };
            selected_indices.insert(*series, indices);
        }
    }
    for hit in hits {
        if hit["kind"] != "point" {
            continue;
        }
        let series = hit["series"].as_u64().unwrap_or(0) as usize;
        let ordinal = *ordinals.entry(series).or_default();
        *ordinals.get_mut(&series).unwrap() += 1;
        let style = &styles[series]["marker"];
        let shape = style["shape"].as_str().unwrap_or("none");
        if shape == "none" && !matches!(mode, 1 | 2 | 8) {
            continue;
        }
        let count = counts[&series];
        let selected = style["count"].as_u64().unwrap_or(120).max(1) as usize;
        if mode != 1
            && mode != 8
            && shape != "none"
            && selected < count
            && !selected_indices[&series].contains(&ordinal)
        {
            continue;
        }
        markers.push(json!({"series":series,"x":hit["x"],"y":hit["y"],"symbol":if shape=="none"{"circle"}else{shape},"source_index":hit["source_index"]}));
    }
    result["main_scene"]["markers"] = json!(markers);
}

/// Reframe cached geometry for presentation choices without recalculating a fit,
/// distribution or summary (nor reading the source arrays again).
pub fn reframe(result: &mut Value) -> Result<(), String> {
    let config = result["plot_edit"]["config"].clone();
    let state = &config["_carbon_axis_state"];
    if state.is_object() {
        result["main_scene"]["axis_powers"] = state["powers"].clone();
    }
    if result["main_scene"]["kind"] != "cartesian" {
        return Ok(());
    }
    let raw = array(&result["main_scene"]["raw_bounds"]);
    if raw.len() != 4 || raw.iter().any(Option::is_none) {
        return Ok(());
    }
    if state.is_object() {
        result["main_scene"]["manual_limits"] = state["limits"].clone();
        result["main_scene"]["axis_powers"] = state["powers"].clone();
    }
    let old = &result["main_scene"]["auto_bounds"];
    let mut x = if result["analysis"]["x_is_numeric"] == false {
        [
            old[0].as_f64().unwrap_or(-0.5),
            old[1].as_f64().unwrap_or(0.5),
        ]
    } else {
        tight_bounds(
            &[raw[0].unwrap(), raw[1].unwrap()],
            config["zero_origin"] == true,
        )
    };
    let mut y = tight_bounds(
        &[raw[2].unwrap(), raw[3].unwrap()],
        config["zero_origin_y"] == true,
    );
    // Datenburg Auto main 2D opts into breathing room. Explicit/manual
    // bounds below retain priority; standalone tight-bound callers stay tight.
    if state["auto_padding"] == true && result["analysis"]["x_is_numeric"] != false {
        let span = x[1] - x[0];
        if config["zero_origin"] != true {
            x[0] -= span * 0.05;
        }
        x[1] += span * 0.05;
    }
    if let Some(padding) = state["y_padding"].as_array().filter(|v| v.len() == 2) {
        let (mut low, mut high) = (raw[2].unwrap(), raw[3].unwrap());
        let zero = config["zero_origin_y"] == true;
        if zero {
            low = 0.;
            if high <= 0. {
                high = 1.;
            }
        }
        if low == high {
            if low == 0. {
                high = 1.;
            } else {
                let pad = (low.abs() * 0.05).max(1.);
                low -= pad;
                high += pad;
            }
        }
        let span = high - low;
        let bottom = if low == 0. {
            0.
        } else {
            padding[0].as_f64().unwrap_or(10.).clamp(0., 50.)
        };
        let top = padding[1].as_f64().unwrap_or(10.).clamp(0., 50.);
        y = [low - span * bottom / 100., high + span * top / 100.];
    }
    result["main_scene"]["auto_bounds"] = json!([x[0], x[1], y[0], y[1]]);
    if state["auto_power"] == true {
        for (axis, offset) in [("x", 0), ("y", 2)] {
            // None means Auto; explicit zero means deliberately unscaled.
            let power = state["powers"][axis].as_i64().unwrap_or_else(|| {
                crate::axes::automatic_scientific_power(
                    raw[offset].unwrap(),
                    raw[offset + 1].unwrap(),
                )
            });
            result["main_scene"]["axis_powers"][axis] = json!(power);
        }
    }
    result["main_scene"]["bounds"] = result["main_scene"]["auto_bounds"].clone();
    for (axis, offset) in [("x", 0), ("y", 2)] {
        if let Some(pair) = result["main_scene"]["manual_limits"][axis]
            .as_array()
            .cloned()
        {
            if pair.len() == 2 {
                result["main_scene"]["bounds"][offset] = pair[0].clone();
                result["main_scene"]["bounds"][offset + 1] = pair[1].clone();
            }
        }
    }
    for offset in [0, 2] {
        let pair = &result["main_scene"]["bounds"];
        if !pair[offset]
            .as_f64()
            .zip(pair[offset + 1].as_f64())
            .is_some_and(|(low, high)| {
                low.is_finite() && high.is_finite() && low < high && (high - low).is_finite()
            })
        {
            return Err("CarbonPlot axis span exceeds the finite display range.".into());
        }
    }
    Ok(())
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs:766-954
// Source file SHA-256: 46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf
fn prepare_xyz(request: &Value, retain: bool) -> Result<Value, String> {
    let entries = request["entries"].as_array().ok_or("Expected XYZ series")?;
    let sources = entries
        .iter()
        .map(XyzSamples::from_entry)
        .collect::<Result<Vec<_>, _>>()?;
    prepare_xyz_samples(request, &sources, retain)
}

/// Use the same presentation for JSON and retained full-resolution series.
pub(crate) fn prepare_xyz_samples(
    request: &Value,
    sources: &[XyzSamples],
    retain: bool,
) -> Result<Value, String> {
    let entries = request["entries"].as_array().ok_or("Expected XYZ series")?;
    let mode = request["config"]["plot_type"].as_i64().unwrap_or(-1);
    if !(0..=12).contains(&mode) {
        return Err(format!("Unknown CarbonPlot main chart type: {mode}"));
    }
    let mut series = Vec::with_capacity(entries.len());
    let mut notes = Vec::new();
    let styles = entries.iter().map(|entry| entry["style"].clone()).collect();
    let count = sources.iter().map(|source| source.points.len()).sum();
    let mut extrema = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    for (_, point) in sources.iter().flat_map(|source| source.points.iter()) {
        for (bounds, &value) in extrema.iter_mut().zip(point) {
            bounds[0] = bounds[0].min(value);
            bounds[1] = bounds[1].max(value);
        }
    }
    let mut limits = [[0., 1.]; 3];
    let mut auto_limits = [[0., 1.]; 3];
    for (a, range) in extrema.into_iter().enumerate() {
        let axis = if a == 0 {
            "x"
        } else if a == 1 {
            "y"
        } else {
            "z"
        };
        let zero = request["config"][if a == 0 {
            "zero_origin"
        } else {
            "zero_origin_y"
        }] == true
            && a < 2;
        limits[a] = padded_range(range, zero);
        if a == 1 && range[0] == 0. {
            limits[a][0] = 0.;
        }
        if a == 1 {
            if let Some(padding) = request["config"]["_carbon_axis_state"]["y_padding"]
                .as_array()
                .filter(|v| v.len() == 2)
            {
                let [mut low, mut high] = range;
                if zero {
                    low = 0.;
                    if high <= 0. {
                        high = 1.;
                    }
                }
                if low.is_finite() && high.is_finite() {
                    if low == high {
                        if low == 0. {
                            high = 1.;
                        } else {
                            let pad = (low.abs() * 0.05).max(1.);
                            low -= pad;
                            high += pad;
                        }
                    }
                    let span = high - low;
                    let bottom = if low == 0. {
                        0.
                    } else {
                        padding[0].as_f64().unwrap_or(10.).clamp(0., 50.)
                    };
                    let top = padding[1].as_f64().unwrap_or(10.).clamp(0., 50.);
                    limits[a] = [low - span * bottom / 100., high + span * top / 100.];
                }
            }
        }
        auto_limits[a] = limits[a];
        if let Some(pair) = request["axis_limits"][axis].as_array() {
            if pair.len() == 2 {
                if let Some((low, high)) = pair[0].as_f64().zip(pair[1].as_f64()) {
                    if low.is_finite() && high.is_finite() && low < high {
                        limits[a] = [low, high];
                    }
                }
            }
        }
        if !limits[a].iter().all(|v| v.is_finite())
            || !(limits[a][1] - limits[a][0]).is_finite()
            || limits[a][0] >= limits[a][1]
        {
            return Err("CarbonPlot XYZ span exceeds the finite display range.".into());
        }
    }
    let camera = &request["camera"];
    let yaw = camera[0].as_f64().unwrap_or(-55.).to_radians();
    let pitch = camera[1]
        .as_f64()
        .unwrap_or(25.)
        .clamp(-85., 85.)
        .to_radians();
    let project = |p: [f64; 3]| {
        let q: [f64; 3] =
            std::array::from_fn(|a| (p[a] - limits[a][0]) / (limits[a][1] - limits[a][0]) - 0.5);
        let u = yaw.cos() * q[0] - yaw.sin() * q[1];
        let depth = yaw.sin() * q[0] + yaw.cos() * q[1];
        [u, pitch.cos() * q[2] - pitch.sin() * depth]
    };
    let mut scene = Scene::default();
    let mut labels = Vec::new();
    for a in 0..3 {
        let origin = [limits[0][0], limits[1][0], limits[2][0]];
        let mut end = origin;
        end[a] = limits[a][1];
        scene.path(
            entries.len(),
            vec![Some(project(origin)), Some(project(end))],
            "axis",
        );
        let name = request["config"][if a == 0 {
            "x_axis_label"
        } else if a == 1 {
            "y_axis_label"
        } else {
            "z_axis_label"
        }]
        .as_str()
        .unwrap_or(if a == 2 { "Z" } else { "" });
        labels.push(json!({"point":project(end),"text":name,"axis":a}));
        for i in 0..=4 {
            let mut p = origin;
            p[a] = limits[a][0] + (limits[a][1] - limits[a][0]) * i as f64 / 4.;
            labels.push(json!({"point":project(p),"value":p[a],"axis":a}));
        }
    }
    for (s, source) in sources.iter().enumerate() {
        let points = &source.points;
        if retain && mode != 12 {
            series.push(json!({"id":entries[s]["id"],"name":entries[s]["name"],"enabled":true,"points":[]}));
            continue;
        }
        let projected = if retain {
            Vec::new()
        } else {
            let mut projected = vec![None; source.len];
            for &(index, point) in points.iter() {
                projected[index] = Some(project(point));
            }
            projected
        };
        if mode == 12 {
            let mut xs: Vec<_> = points.iter().map(|(_, p)| p[0]).collect();
            xs.sort_by(f64::total_cmp);
            xs.dedup();
            let mut ys: Vec<_> = points.iter().map(|(_, p)| p[1]).collect();
            ys.sort_by(f64::total_cmp);
            ys.dedup();
            let mut grid = std::collections::HashMap::new();
            for &(_, p) in points.iter() {
                grid.insert((p[0].to_bits(), p[1].to_bits()), p);
            }
            if xs.len() < 2
                || ys.len() < 2
                || xs.len().checked_mul(ys.len()) != Some(source.len)
                || grid.len() != source.len
            {
                notes.push(format!(
                    "{}: surface wireframe requires a unique rectangular XYZ grid.",
                    entries[s]["name"].as_str().unwrap_or("Series")
                ));
            } else if !retain {
                for y in &ys {
                    scene.path(
                        s,
                        xs.iter()
                            .map(|x| grid.get(&(x.to_bits(), y.to_bits())).map(|p| project(*p)))
                            .collect(),
                        "line",
                    );
                }
                for x in &xs {
                    scene.path(
                        s,
                        ys.iter()
                            .map(|y| grid.get(&(x.to_bits(), y.to_bits())).map(|p| project(*p)))
                            .collect(),
                        "line",
                    );
                }
            }
        } else if mode != 1 {
            scene.path(s, projected.clone(), "line");
        }
        let mut inspection = Vec::new();
        if !retain {
            for &(i, p) in points.iter() {
                let xy = projected[i].expect("every valid point was projected");
                if mode == 1 || mode == 2 {
                    scene
                        .markers
                        .push(json!({"series":s,"x":xy[0],"y":xy[1],"symbol":"circle"}));
                }
                scene.hits.push(
                    json!({"series":s,"x":xy[0],"y":xy[1],"xyz":p,"source_index":i,"kind":"point"}),
                );
                inspection.push(json!({"x":p[0],"y":p[1],"z":p[2],"raw_y":p[1],"source_index":i}));
            }
        }
        series.push(json!({"id":entries[s]["id"],"name":entries[s]["name"],"enabled":true,"points":inspection}));
    }
    let mut scene = json!({"kind":"xyz","paths":scene.paths,"fills":scene.fills,"markers":scene.markers,"hits":scene.hits,"labels":labels,"bounds":[-0.85,0.85,-0.85,0.85],"limits":limits,"auto_limits":auto_limits,"camera":[yaw.to_degrees(),pitch.to_degrees()],"notes":notes});
    if retain {
        scene["retained_xyz"] = Value::Bool(true);
    }
    snapshot(request, series, styles, count, vec![], scene)
}

pub fn prepare(request: &Value) -> crate::Result<Value> {
    prepare_impl(request).map_err(crate::Error::MainPlot)
}
pub fn prepare_render(request: &Value) -> crate::Result<(Value, MainPaths)> {
    prepare_render_impl(request).map_err(crate::Error::MainPlot)
}
pub fn rename_series(
    request: &mut Value,
    result: &mut Value,
    names: &[String],
) -> crate::Result<()> {
    rename_series_impl(request, result, names).map_err(crate::Error::MainPlot)
}
