use super::*;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_main.rs:766-954
// Source file SHA-256: 46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf
pub(super) fn prepare_xyz(request: &Value, retain: bool) -> Result<Value, String> {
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
            series.push(
                json!({"id":entries[s]["id"],"name":entries[s]["name"],"enabled":true,"points":[]}),
            );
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
