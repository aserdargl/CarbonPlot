// Source recipes (translated expectations, not copied Python/Qt wrappers):
// D:/MySoftware/Datenburg/tests/test_carbon_plot_3d_raster_golden.py:16-28
// SHA-256 f38d0865ef387c7775ec08806dabb9c00f59c19e6e6ef164dea2573de4d87981
// Other source ranges/hashes: docs/PROVENANCE.md, checked by extract_stage3c1.py.
use carbonplot_core::{
    executor::Executor,
    gpu3d,
    scene3d::{raster_plan, validate_view, Scene3D},
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn scene(input: Value) -> Scene3D {
    Scene3D::from_json(&input.to_string()).unwrap()
}
fn packet(
    s: &mut Scene3D,
    camera: &Value,
    style: &Value,
    w: usize,
    h: usize,
    vector: bool,
) -> Value {
    serde_json::from_str(
        &s.frame_json(&camera.to_string(), w, h, &style.to_string(), vector)
            .unwrap(),
    )
    .unwrap()
}
fn draw(s: &mut Scene3D, camera: &Value, style: &Value, w: usize, h: usize) -> (Value, Vec<u8>) {
    let mut p = packet(s, camera, style, w, h, true);
    p.as_object_mut().unwrap().shift_remove("generation");
    (p, s.raster_frame().unwrap())
}
fn stats(s: &Scene3D) -> Value {
    serde_json::from_str(&s.statistics_json()).unwrap()
}
fn centroid(p: &Value) -> [f64; 2] {
    std::array::from_fn(|a| {
        p["triangles"][0]["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v[a].as_f64().unwrap())
            .sum::<f64>()
            / 3.
    })
}
fn pick(s: &Scene3D, xy: [f64; 2], radius: f64) -> Value {
    serde_json::from_str(&s.pick_json(xy[0], xy[1], radius).unwrap()).unwrap()
}

#[test]
fn nearby_large_xyz_values_have_distinct_cpu_and_gpu_labels() {
    let origin = 1e12;
    let mut s = scene(json!({
        "matrix": [[origin, origin+1.], [origin+3., origin+4.]],
        "x_labels": ["1000000000000", "1000000000004"],
        "y_labels": ["-1000000000000", "-999999999996"],
    }));
    for power in [0, 3] {
        let style = json!({
            "mode":"surface",
            "main_tick_labels":{"powers":[power, 0, 0],"digits":3},
        });
        let cpu = packet(&mut s, &json!({}), &style, 760, 500, false);
        let (meta, _) = gpu3d::payload(&s, &style.to_string()).unwrap();
        let gpu: Value = serde_json::from_str(&meta).unwrap();
        for (axis, title) in ["X (+1e12)", "Y (-1e12)", "Z (+1e12)"].iter().enumerate() {
            assert_eq!(cpu["axes"][axis]["title"], *title);
            let gpu_title = if axis == 0 && power != 0 {
                format!("{title} ×10^{power}")
            } else {
                (*title).to_owned()
            };
            assert_eq!(gpu["axis_titles"][axis], gpu_title);
            let ticks = cpu["axes"][axis]["ticks"].as_array().unwrap();
            let start = if axis == 1 { -origin } else { origin };
            assert_eq!(ticks.len(), 5);
            let multiplier = 10_f64.powi(if axis == 0 { power } else { 0 });
            for (i, tick) in ticks.iter().enumerate() {
                assert_eq!(tick["value"], start + i as f64);
                let text = tick["text"].as_str().unwrap();
                assert_eq!(text, gpu["ticks"][axis][i]["label"]);
                assert_eq!(
                    start + text.parse::<f64>().unwrap() * multiplier,
                    start + i as f64
                );
            }
        }
        assert_eq!(gpu["labels"], json!(["X", "Y", "Z"]));
        assert_eq!(gpu["colorbar_labels"], cpu["colorbar_labels"]);
        for (i, label) in cpu["colorbar_labels"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            assert_eq!(
                label.as_str().unwrap().parse::<f64>().unwrap(),
                origin + i as f64
            );
        }
    }
}

#[test]
fn ordinary_and_categorical_xyz_labels_keep_the_existing_format() {
    let mut s = scene(json!({
        "matrix": [[0., 1.], [3., 4.]], "x_labels": ["north", "south"]
    }));
    let style = json!({"mode":"surface"});
    let cpu = packet(&mut s, &json!({}), &style, 760, 500, false);
    let (meta, _) = gpu3d::payload(&s, &style.to_string()).unwrap();
    let gpu: Value = serde_json::from_str(&meta).unwrap();
    let axes = cpu["axes"].as_array().unwrap();
    assert!(axes
        .iter()
        .all(|axis| axis.get("refined_tick_power").is_none()));
    assert!(cpu.get("colorbar_labels").is_none());
    assert!(gpu.get("colorbar_labels").is_none());
    assert!(gpu.get("axis_titles").is_none());
    assert_eq!(cpu["axes"][0]["ticks"][0]["text"], "north");
    assert_eq!(cpu["axes"][0]["ticks"][1]["text"], "south");
    assert_eq!(cpu["axes"][2]["ticks"][4]["text"], "4");
    assert_eq!(gpu["ticks"][2][4]["label"], "4");
}

#[test]
fn frozen_raster_golden_ten_cases_all_workers() {
    let golden: Value = serde_json::from_str(include_str!(
        "../../../fixtures/carbon_plot_3d_raster_golden.json"
    ))
    .unwrap();
    assert_eq!(golden["cases"].as_object().unwrap().len(), 10);
    for (label, hash) in golden["cases"].as_object().unwrap() {
        let mut parts = label.splitn(3, '-');
        let n: usize = parts.next().unwrap().parse().unwrap();
        let steep = parts.next().unwrap() == "steep";
        let mode = parts.next().unwrap();
        // Exact operation order of test_carbon_plot_3d_raster_golden.py:16-19.
        let matrix: Vec<Vec<f64>> = (0..n)
            .map(|y| {
                (0..n)
                    .map(|x| {
                        let (x, y) = (x as f64, y as f64);
                        if steep {
                            40.0 * (x * 0.45).sin() * (y * 0.37).cos() + 0.02 * x
                        } else {
                            (x * 0.011).sin() * (y * 0.017).cos() * 4.0 + x * 0.0003
                        }
                    })
                    .collect()
            })
            .collect();
        let input = json!({"matrix":matrix,"mode":"surface"}).to_string();
        for workers in [1, 2, 4, 8] {
            let mut s = Scene3D::with_executor(&input, Executor::new(workers).unwrap()).unwrap();
            s.ensure_frame(
                &s.camera_json(),
                760,
                500,
                &json!({"mode":mode,"minor_grid":true}).to_string(),
            )
            .unwrap();
            let pixels = s.raster_frame().unwrap();
            assert_eq!(pixels.len(), 760 * 500 * 4);
            assert_eq!(
                format!("{:x}", Sha256::digest(&pixels)),
                hash.as_str().unwrap(),
                "{label}, workers={workers}"
            );
        }
    }
}

#[test]
fn retained_surface_matches_fresh_scene_on_camera_material_and_size_changes() {
    let matrix: Vec<Vec<Option<f64>>> = (0..6)
        .map(|y| {
            (0..7)
                .map(|x| {
                    if (x, y) == (2, 2) {
                        None
                    } else {
                        Some((x * x + y) as f64 / 5.)
                    }
                })
                .collect()
        })
        .collect();
    let input =
        json!({"matrix":matrix,"labels":["Strain ε","Distance","Stress σ"],"mode":"surface"});
    for mode in ["surface", "surface_wire", "wireframe", "hidden_line"] {
        for ratio in [1., 2.] {
            let mut retained = scene(input.clone());
            for (i, camera) in [
                json!({"yaw":-38.,"pitch":28.}),
                json!({"yaw":60.,"pitch":-20.}),
                json!({"projection":"perspective","yaw":90.,"pitch":30.,"equal_scale":true}),
                json!({"yaw":-38.,"pitch":28.}),
            ]
            .iter()
            .enumerate()
            {
                let mut style =
                    json!({"mode":mode,"grid":i%2!=0,"smooth":i!=2,"pixel_ratio":ratio});
                if i >= 2 {
                    style["palette"] = json!([[255, 0, 0], [0, 255, 0], [0, 0, 255]]);
                }
                let (w, h) = (
                    (380. * ratio) as usize,
                    ((280 + 10 * i) as f64 * ratio) as usize,
                );
                let mut fresh = scene(input.clone());
                let actual = draw(&mut retained, camera, &style, w, h);
                assert_eq!(actual, draw(&mut fresh, camera, &style, w, h));
                if !actual.0["triangles"].as_array().unwrap().is_empty() {
                    let xy = centroid(&actual.0);
                    assert_eq!(pick(&retained, xy, 0.), pick(&fresh, xy, 0.));
                }
            }
        }
    }
}

#[test]
fn series_colors_opacity_and_gaps_survive_repeated_camera_frames() {
    for mode in ["points", "lines", "line_points"] {
        let input = json!({"series":[{"id":"a","points":[[0,0,0],null,[1,2,3],[2,3,1]]},{"id":"b","points":[[0,0,1],[2,2,3]]}],"mode":mode});
        let mut retained = scene(input.clone());
        for i in 0..5 {
            let camera = json!({"yaw":-30.+i as f64*20.,"pitch":25.});
            let style = json!({"mode":mode,"grid":false,"colors":[[20+i*10,60,180,128],[180,30,40,255]],"sizes":[3.+i as f64,5.],"widths":[1.+i as f64/4.,2.],"shapes":if i%2!=0{["circle","triangle"]}else{["diamond","square"]}});
            assert_eq!(
                draw(&mut retained, &camera, &style, 420, 300),
                draw(&mut scene(input.clone()), &camera, &style, 420, 300)
            );
        }
    }
}

#[test]
fn invalid_material_does_not_poison_cached_colors_or_topology() {
    let mut s = scene(json!({"matrix":[[1.,2.],[3.,4.]]}));
    let camera = json!({"yaw":20.,"pitch":35.});
    let style = json!({"mode":"surface","grid":false});
    let expected = draw(&mut s, &camera, &style, 420, 300);
    for bad in [
        json!({"mode":"surface","palette":[]}),
        json!({"mode":"surface","shapes":["unknown"]}),
    ] {
        assert!(s
            .frame_json(&camera.to_string(), 420, 300, &bad.to_string(), false)
            .is_err());
    }
    assert_eq!(expected, draw(&mut s, &camera, &style, 420, 300));
    assert_eq!(stats(&s)["triangles"], 2);
}

#[test]
fn descending_coordinates_log_interpolation_and_clip() {
    let input = json!({"matrix":[[1.,10.],[10.,100.]],"x_labels":["2","1"],"y_labels":["1","2"],"log_axes":[false,false,true]});
    let mut s = scene(input.clone());
    for camera in [
        json!({"yaw":-38.,"pitch":28.}),
        json!({"yaw":30.,"pitch":40.}),
    ] {
        let (p, pixels) = draw(
            &mut s,
            &camera,
            &json!({"mode":"surface","grid":false}),
            420,
            300,
        );
        assert_eq!(p["limits"][0], json!([1., 2.]));
        assert_eq!(p["samples"][0]["xyz"][0], 2.);
        let picked = pick(&s, centroid(&p), 0.);
        assert_eq!(picked["kind"], "surface");
        let values: [f64; 4] = [1., 10., 10., 100.];
        let expected = 10_f64.powf(
            picked["source_indices"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| values[i.as_u64().unwrap() as usize].log10())
                .sum::<f64>()
                / 3.,
        );
        assert!((picked["xyz"][2].as_f64().unwrap() - expected).abs() < 1e-10);
        assert_eq!(
            (p, pixels),
            draw(
                &mut scene(input.clone()),
                &camera,
                &json!({"mode":"surface","grid":false}),
                420,
                300
            )
        );
        assert!(pick(&s, [-10., -10.], 1000.).is_null());
    }
    let mut bad = input;
    bad["x_labels"] = json!(["1", "1"]);
    assert!(Scene3D::from_json(&bad.to_string())
        .err()
        .unwrap()
        .to_string()
        .contains("monotonic"));
    let mut numeric =
        scene(json!({"matrix":[[1,2,3],[4,5,6]],"x_labels":["10","2","0"],"y_labels":["20","5"]}));
    let p = packet(&mut numeric, &json!({}), &json!({}), 760, 500, false);
    for (i, xyz) in [[10., 20., 1.], [2., 20., 2.], [0., 20., 3.]]
        .iter()
        .enumerate()
    {
        assert_eq!(p["samples"][i]["xyz"], json!(xyz));
    }
}

#[test]
fn marker_classification_keeps_analytic_coverage_and_subpixel_samples() {
    for (shape, count) in [
        ("circle", 49),
        ("square", 81),
        ("diamond", 41),
        ("triangle", 41),
        ("none", 0),
    ] {
        let mut s = scene(
            json!({"series":[{"points":[[0.,0.,0.],[1.,0.,1.],[0.5,0.,0.5]]}],"mode":"points"}),
        );
        let (p, pixels) = draw(
            &mut s,
            &json!({"yaw":0.,"pitch":0.}),
            &json!({"mode":"points","grid":false,"sizes":[8.],"shapes":[shape]}),
            420,
            300,
        );
        let x = p["samples"][2]["point"][0].as_f64().unwrap().floor() as usize;
        let y = p["samples"][2]["point"][1].as_f64().unwrap().floor() as usize;
        let alpha = |x, y| pixels[(y * 420 + x) * 4 + 3] != 0;
        assert_eq!(
            (y - 5..=y + 5)
                .flat_map(|y| (x - 5..=x + 5).map(move |x| (x, y)))
                .filter(|&(x, y)| alpha(x, y))
                .count(),
            count
        );
        assert_eq!(alpha(x + 3, y + 3), ["square", "triangle"].contains(&shape));
        assert_eq!(alpha(x + 3, y - 3), shape == "square");
        let mut tiny = scene(json!({"series":[{"points":[[0,0,0]]}],"mode":"points"}));
        packet(
            &mut tiny,
            &json!({}),
            &json!({"mode":"points","grid":false,"pixel_ratio":0.005,"sizes":[0.035],"widths":[0.005],"shapes":[shape]}),
            100,
            100,
            false,
        );
        assert_eq!(
            tiny.raster_frame()
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] != 0),
            shape != "none"
        );
    }
}

#[test]
fn depth_tie_precision_camera_atomicity_gaps_and_full_export() {
    let mut s = scene(json!({"series":[{"id":"raw","points":[[0,-1,0],[0,1,0]]}],"mode":"points"}));
    let p = packet(
        &mut s,
        &json!({"yaw":0,"pitch":0}),
        &json!({"mode":"points","grid":false}),
        760,
        500,
        false,
    );
    assert_eq!(p["samples"][0]["point"][0], p["samples"][1]["point"][0]);
    assert_eq!(p["samples"][0]["point"][1], p["samples"][1]["point"][1]);
    assert_eq!(s.raster_frame().unwrap().len(), 760 * 500 * 4);
    assert!(s.depth_ready());
    let xy = std::array::from_fn(|i| p["samples"][1]["point"][i].as_f64().unwrap());
    let picked = pick(&s, xy, 10.);
    assert_eq!(picked["xyz"], json!([0., 1., 0.]));
    assert_eq!(picked["source_index"], 1);
    assert_eq!(picked["series_id"], "raw");
    assert_eq!(picked["interpolated"], false);
    let mut s = scene(json!({"series":[{"points":[[1e12,0,1],[1e12+0.25,2,4]]}],"mode":"points"}));
    let camera: Value = serde_json::from_str(&s.camera_json()).unwrap();
    let style = json!({"mode":"points","grid":false});
    let original = packet(&mut s, &camera, &style, 760, 500, false);
    assert_eq!(original, packet(&mut s, &camera, &style, 760, 500, false));
    assert!(s
        .ensure_frame("{\"zoom\":-1}", 760, 500, &style.to_string())
        .is_err());
    assert_eq!(stats(&s)["frame_generation"], original["generation"]);
    let rotated: Value =
        serde_json::from_str(&s.navigate_json("orbit", 40., 20.).unwrap()).unwrap();
    let p = packet(&mut s, &rotated, &style, 760, 500, false);
    assert_eq!(
        p["generation"].as_u64().unwrap(),
        original["generation"].as_u64().unwrap() + 1
    );
    assert_eq!(p["samples"][1]["xyz"][0], 1e12 + 0.25);
    assert_ne!(p["samples"][1]["point"], original["samples"][1]["point"]);
    let p = packet(
        &mut s,
        &json!({"projection":"perspective"}),
        &style,
        760,
        500,
        false,
    );
    assert_eq!(p["samples"][1]["xyz"], json!([1e12 + 0.25, 2., 4.]));
    let mut log = scene(
        json!({"series":[{"points":[[1,1,10],[0,2,20],[100,3,30]]}],"mode":"lines","log_axes":[true,false,false]}),
    );
    assert_eq!(stats(&log)["points"], 2);
    assert_eq!(stats(&log)["segments"], 0);
    let p = packet(
        &mut log,
        &json!({}),
        &json!({"mode":"lines"}),
        760,
        500,
        false,
    );
    assert_eq!(p["samples"][1]["source_index"], 2);
    let mut surface =
        scene(json!({"series":[{"points":[[0,0,0],[1,0,1],[0,1,1],[1,1,2]]}],"mode":"surface"}));
    let p = packet(
        &mut surface,
        &json!({}),
        &json!({"mode":"surface","grid":false}),
        760,
        500,
        true,
    );
    let picked = pick(&surface, centroid(&p), 0.);
    assert_eq!(picked["interpolated"], true);
    assert_eq!(picked["source_indices"].as_array().unwrap().len(), 3);
    let xyz = &picked["xyz"];
    assert!(
        (xyz[2].as_f64().unwrap() - xyz[0].as_f64().unwrap() - xyz[1].as_f64().unwrap()).abs()
            < 1e-10
    );
    let points: Vec<_> = (0..5000).map(|i| [i, i % 17, i % 11]).collect();
    let mut s = scene(json!({"series":[{"points":points}],"mode":"lines"}));
    assert_eq!(
        packet(
            &mut s,
            &json!({}),
            &json!({"mode":"lines"}),
            760,
            500,
            false
        )["samples"]
            .as_array()
            .unwrap()
            .len(),
        4096
    );
    let p = packet(&mut s, &json!({}), &json!({"mode":"lines"}), 760, 500, true);
    assert_eq!(p["samples"].as_array().unwrap().len(), 5000);
    assert_eq!(p["lines"].as_array().unwrap().len(), 4999);
}

#[test]
fn saved_view_and_raster_budget() {
    let state = json!({"camera":{"projection":"perspective","pan":[0.1,-0.2]},"material":"surface_wire","lighting":false});
    assert_eq!(
        validate_view(state.clone()).unwrap()["camera"]["pan"],
        json!([0.1, -0.2])
    );
    let mut bad = state;
    bad["camera"]["typo"] = json!(1);
    assert!(validate_view(bad).is_err());
    for (w, h) in [
        (960., 600.),
        (3840., 2160.),
        (6000., 180.),
        (180., 6000.),
        (9000., 100.),
        (12000., 9000.),
    ] {
        for dpr in [1., 1.25, 2., 3.] {
            for scale in [1., 4.] {
                let (rw, rh, ratio) = raster_plan(w, h, dpr, scale, true, false).unwrap();
                assert!((32..=8192).contains(&rw) && (32..=8192).contains(&rh));
                assert!(rw * rh <= 16_777_216);
                assert!(ratio > 0. && ratio <= 8.);
                assert!(
                    (rw as f64 - w * ratio).abs() < 1.01 && (rh as f64 - h * ratio).abs() < 1.01
                );
            }
        }
    }
    for i in 0..4 {
        for bad in [0., -1., f64::NAN, f64::INFINITY] {
            let mut v = [960., 600., 1., 1.];
            v[i] = bad;
            assert!(raster_plan(v[0], v[1], v[2], v[3], true, false).is_err());
        }
    }
}

#[test]
fn native_log_surface_and_depth_tested_patterns_shapes() {
    let mut surface = scene(
        json!({"series":[{"points":[[0,0,1],[1,0,10],[0,1,10],[1,1,100]]}],"mode":"surface","log_axes":[false,false,true]}),
    );
    let p = packet(
        &mut surface,
        &json!({"yaw":-38.,"pitch":90.}),
        &json!({"mode":"surface","grid":false}),
        760,
        500,
        true,
    );
    let picked = pick(&surface, centroid(&p), 0.);
    let xyz = &picked["xyz"];
    assert!(
        (xyz[2].as_f64().unwrap()
            - 10_f64.powf(xyz[0].as_f64().unwrap() + xyz[1].as_f64().unwrap()))
        .abs()
            < 1e-10
    );
    assert!(pick(&surface, [-10., -10.], 1000.).is_null());
    let mut s = scene(json!({"series":[{"points":[[0,0,0],[1,0,0]]}],"mode":"lines"}));
    packet(
        &mut s,
        &json!({"yaw":0.,"pitch":0.}),
        &json!({"mode":"lines","grid":false,"widths":[2.],"dashes":[[6.,4.]],"pattern_colors":[[[255,0,0,255],[0,0,255,255]]]}),
        760,
        500,
        false,
    );
    let pixels = s.raster_frame().unwrap();
    for color in [[255, 0, 0, 255], [0, 0, 255, 255], [0, 0, 0, 0]] {
        assert!(pixels.as_chunks::<4>().0.contains(&color));
    }
    let mut point = scene(json!({"series":[{"points":[[0,0,0]]}],"mode":"points"}));
    let mut areas = Vec::new();
    for shape in ["circle", "square", "diamond", "triangle", "none"] {
        packet(
            &mut point,
            &json!({"yaw":0.,"pitch":0.}),
            &json!({"mode":"points","grid":false,"shapes":[shape],"sizes":[20.]}),
            760,
            500,
            false,
        );
        areas.push(
            point
                .raster_frame()
                .unwrap()
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[3] > 0)
                .count(),
        );
    }
    assert!(
        areas[1] > areas[0] && areas[0] > areas[2] && areas[2] > 0 && areas[3] > 0 && areas[4] == 0
    );
    packet(
        &mut point,
        &json!({"yaw":0.,"pitch":0.}),
        &json!({"mode":"points","grid":false,"shapes":["square"],"sizes":[40.],"pixel_ratio":2.}),
        760,
        500,
        false,
    );
    let area = point
        .raster_frame()
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] > 0)
        .count() as f64;
    assert!((area - 4. * areas[1] as f64).abs() <= 0.12 * (4. * areas[1] as f64));
    assert!(point
        .frame_json(
            "{}",
            760,
            500,
            "{\"mode\":\"lines\",\"dashes\":[[0,0]]}",
            false
        )
        .is_err());
    let mut s = scene(json!({"series":[{"points":[[0,0,1],[1,2,3]]}],"mode":"points"}));
    let original = packet(
        &mut s,
        &json!({}),
        &json!({"mode":"points","grid":false}),
        760,
        500,
        false,
    );
    assert!(s
        .frame_json("{\"zoom\":-1}", 760, 500, "{}", false)
        .is_err());
    assert_eq!(stats(&s)["frame_generation"], original["generation"]);
    let p = packet(
        &mut s,
        &json!({"projection":"perspective"}),
        &json!({"mode":"points","grid":false}),
        760,
        500,
        false,
    );
    assert_eq!(p["samples"][1]["xyz"], json!([1., 2., 3.]));
    assert_ne!(p["samples"][1]["point"], original["samples"][1]["point"]);
}

fn u32s(meta: &Value, data: &[u8], field: &str, n: usize) -> Vec<u32> {
    let offset = meta["offsets"][field].as_u64().unwrap() as usize;
    data[offset..offset + n * 4]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| u32::from_le_bytes(*b))
        .collect()
}
fn f64s(meta: &Value, data: &[u8], field: &str, n: usize) -> Vec<f64> {
    let offset = meta["offsets"][field].as_u64().unwrap() as usize;
    data[offset..offset + n * 8]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|b| f64::from_le_bytes(*b))
        .collect()
}

#[test]
fn gpu_raw_f64_identities_gaps_exact_topology_and_shared_colors() {
    let s = scene(
        json!({"series":[{"name":"Measured (K)","points":[[1e12,0,1],null,[1e12+0.25,2,4],[1e12+0.5,3,5]]}],"mode":"lines"}),
    );
    let (m, b) = gpu3d::payload(&s, "{\"mode\":\"lines\"}").unwrap();
    let m: Value = serde_json::from_str(&m).unwrap();
    assert_eq!(m["version"], 1);
    assert_eq!(m["byteLength"], b.len());
    assert_eq!(m["vertices"], 3);
    assert_eq!(m["names"], json!(["Measured (K)"]));
    assert_eq!(
        f64s(&m, &b, "raw", 9),
        [1e12, 0., 1., 1e12 + 0.25, 2., 4., 1e12 + 0.5, 3., 5.]
    );
    assert_eq!(u32s(&m, &b, "identities", 6), [0, 0, 0, 2, 0, 3]);
    assert_eq!(u32s(&m, &b, "lines", 2), [1, 2]);
    let mut s = scene(json!({"matrix":[[1,2],[3,4]],"labels":["X (m)","Y (s)","Z (K)"]}));
    let (m, b) = gpu3d::payload(&s, "{}").unwrap();
    let m: Value = serde_json::from_str(&m).unwrap();
    assert_eq!(m["vertices"], 4);
    assert_eq!(m["triangleIndices"], 6);
    assert_eq!(m["lineIndices"], 8);
    assert_eq!(u32s(&m, &b, "triangles", 6), [0, 1, 3, 0, 3, 2]);
    let p = packet(&mut s, &json!({}), &json!({}), 600, 400, true);
    let raw = f64s(&m, &b, "raw", 12);
    for (i, sample) in p["samples"].as_array().unwrap().iter().enumerate() {
        assert_eq!(sample["xyz"], json!(&raw[i * 3..i * 3 + 3]));
    }
    let rgb: Vec<_> = u32s(&m, &b, "colors", 12)
        .into_iter()
        .map(|v| (f32::from_bits(v) * 255.).round_ties_even() as u8)
        .collect();
    let ids = u32s(&m, &b, "triangles", 6);
    for face in p["triangles"].as_array().unwrap() {
        assert!(ids.as_chunks::<3>().0.iter().any(|ids| ids
            .iter()
            .enumerate()
            .all(|(i, &id)| (0..3).all(|a| face["colors"][i][a] == rgb[id as usize * 3 + a]))));
    }
    assert_eq!(m["labels"], json!(["X (m)", "Y (s)", "Z (K)"]));
}

#[test]
fn gpu_modes_lengths_invalid_material_camera_and_no_decimation() {
    let mut s = scene(json!({"matrix":[[1,2],[3,4]]}));
    for mode in [
        "surface",
        "surface_wire",
        "wireframe",
        "hidden_line",
        "points",
        "lines",
        "line_points",
    ] {
        let (m, b) = gpu3d::payload(&s, &json!({"mode":mode}).to_string()).unwrap();
        let m: Value = serde_json::from_str(&m).unwrap();
        assert_eq!(m["mode"], mode);
        assert_eq!(
            b.len(),
            m["vertices"].as_u64().unwrap() as usize * 68
                + (m["triangleIndices"].as_u64().unwrap() + m["lineIndices"].as_u64().unwrap())
                    as usize
                    * 4
        );
        assert_eq!(m["offsets"]["raw"].as_u64().unwrap() % 8, 0);
    }
    for bad in [
        json!({"mode":"bars"}),
        json!({"palette":[]}),
        json!({"palette":[[0,0,0]]}),
        json!({"unknown":true}),
        json!({"colors":[[1,2,3,100]]}),
        json!({"dashes":[[2,3]]}),
        json!({"shapes":["square"]}),
        json!({"sizes":[2,3]}),
        json!({"sizes":[-1]}),
    ] {
        assert!(gpu3d::payload(&s, &bad.to_string()).is_err());
    }
    let before = stats(&s);
    s.gpu_camera_json("{\"yaw\":32}").unwrap();
    assert_eq!(stats(&s), before);
    assert!(!s.depth_ready());
    assert!(s.gpu_camera_json("{\"zoom\":-1}").is_err());
    assert_eq!(
        serde_json::from_str::<Value>(&s.camera_json()).unwrap()["yaw"],
        32.
    );
    let points: Vec<_> = (0..100_001).map(|i| [i, i % 7, i % 13]).collect();
    let s = scene(json!({"series":[{"points":points}],"mode":"points"}));
    let (m, b) = gpu3d::payload(&s, "{\"mode\":\"points\"}").unwrap();
    let m: Value = serde_json::from_str(&m).unwrap();
    assert_eq!(m["vertices"], 100_001);
    for (i, ids) in u32s(&m, &b, "identities", 200_002)
        .as_chunks::<2>()
        .0
        .iter()
        .enumerate()
    {
        assert_eq!(*ids, [0, i as u32]);
    }
    let matrix: Vec<Vec<_>> = (0..80).map(|j| (0..75).map(|i| i + j).collect()).collect();
    let input = json!({"matrix":matrix}).to_string();
    let mut baseline = None;
    for workers in [1, 2, 4, 8] {
        let s = Scene3D::with_executor(&input, Executor::new(workers).unwrap()).unwrap();
        let output = gpu3d::payload(&s, "{}").unwrap();
        if let Some(ref expected) = baseline {
            assert_eq!(&output, expected);
        } else {
            baseline = Some(output);
        }
    }
}

#[test]
fn indexed_closed_mesh_preserves_vertical_faces_and_checks_indices() {
    let points = json!([[0., 0., 0.], [0., 0., 1.], [0., 1., 0.], [1., 0., 0.]]);
    let faces = json!([[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]]);
    let mut s = scene(json!({"mode":"surface","series":[
        {"points":points,"triangles":faces},
        {"points":[[0.,0.,1.],[0.,1.,1.]],"triangles":[],"segments":[[0,1]]}
    ]}));
    assert_eq!(stats(&s)["triangles"], 4);
    assert_eq!(stats(&s)["segments"], 7);
    let style = json!({"mode":"surface","solid_surfaces":true,"smooth":false,
                       "line_series":[1],"colors":[[30,120,180,240],[230,23,12,255]]});
    let (p, pixels) = draw(&mut s, &json!({}), &style, 480, 400);
    assert_eq!(p["triangle_count"], 4);
    assert!(pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[2] > 100 && p[1] > 70 && p[0] < 45));
    assert!(pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|p| p[0] > 150 && p[1] < 50));
    for face in [json!([0, 1, 4]), json!([0, 1, 2])] {
        let input = json!({"mode":"surface","series":[{"points":[[0,0,0],[0,0,1],null],"triangles":[face]}]});
        assert!(Scene3D::from_json(&input.to_string()).is_err());
    }
}

#[test]
fn top_engineering_camera_has_positive_x_right_and_positive_y_up() {
    let mut s = scene(json!({"mode":"points","series":[{"points":[[0,0,0],[1,0,0],[0,1,0]]}]}));
    let p = packet(
        &mut s,
        &json!({"yaw":0,"pitch":90,"view_up":[0,1,0]}),
        &json!({"mode":"points"}),
        480,
        320,
        false,
    );
    let samples = p["samples"].as_array().unwrap();
    let at = |i: usize, k: usize| samples[i]["point"][k].as_f64().unwrap();
    assert!(at(1, 0) > at(0, 0));
    assert!(at(2, 1) < at(0, 1));
}
