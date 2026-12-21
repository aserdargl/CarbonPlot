//! Pure expectations from fixtures/INVENTORY.md; host lifecycle is not modeled.
use carbonplot_core::{coordinates::Projection, executor::Executor, paint, picking::PickIndex};
use serde_json::{json, Value};

fn bits(hit: Option<(usize, usize, f64, f64, f64, f64)>) -> Option<(usize, usize, [u64; 4])> {
    hit.map(|h| (h.0, h.1, [h.2, h.3, h.4, h.5].map(f64::to_bits)))
}
fn check(request: &Value, d: [f64; 4], r: [f64; 4], p: [f64; 2], radius: f64) {
    let index = PickIndex::new(request);
    let actual = index.as_ref().map_or_else(
        || paint::pick(request, d, r, p, radius),
        |i| i.pick(request, d, r, p, radius),
    );
    assert_eq!(bits(actual), bits(paint::pick(request, d, r, p, radius)));
}

#[test]
fn boundary_and_last_source_ties() {
    let x: Vec<_> = [0., 1., -1., 0.].into_iter().cycle().take(1024).collect();
    let y: Vec<_> = [1., 0., 0., -1.].into_iter().cycle().take(1024).collect();
    let entry = json!({"x":x,"y":y});
    let request = json!({"entries":[entry.clone(),entry]});
    let d = [-1., 1., -1., 1.];
    let r = [0., 0., 20., 20.];
    for radius in [
        0.,
        10_f64.next_down(),
        10.,
        10_f64.next_up(),
        -10.,
        1e308,
        f64::INFINITY,
        f64::NAN,
    ] {
        check(&request, d, r, [10., 10.], radius);
    }
    let h = PickIndex::new(&request)
        .unwrap()
        .pick(&request, d, r, [10., 10.], 10.)
        .unwrap();
    assert_eq!((h.0, h.1), (1, 1023));
}

#[test]
fn source_replacement_mutation_style_empty_and_nonfinite_queries() {
    let x: Vec<_> = (0..2048).map(|i| i as f64 * (100. / 2047.)).collect();
    let mut req = json!({"entries":[{"x":x,"y":x.iter().map(|v|v.sin()).collect::<Vec<_>>()},
        {"x":x,"y":x.iter().map(|v|v.cos()).collect::<Vec<_>>()}]});
    for step in 0..6 {
        match step {
            1 => {
                for y in req["entries"][0]["y"].as_array_mut().unwrap() {
                    *y = json!(y.as_f64().unwrap() + 0.5);
                }
            }
            2 => req["entries"].as_array_mut().unwrap().reverse(),
            3 => req["entries"][0]["x"].as_array_mut().unwrap().reverse(),
            4 => req["entries"][0]["style"] = json!({"color":"#DC2626"}),
            5 => req = serde_json::from_str(&req.to_string()).unwrap(),
            _ => (),
        }
        for p in [[40., 270.], [100., 200.], [400., 300.], [800., 400.]] {
            check(&req, [0., 100., -2., 2.], [40., 20., 760., 500.], p, 50.);
        }
    }
    for (d, r) in [
        ([f64::NAN, 2., 0., 20.], [0., 0., 600., 400.]),
        ([-2., 2., 0., 20.], [0., 0., f64::INFINITY, 400.]),
    ] {
        check(&req, d, r, [300., 200.], 10.);
    }
    let empty = json!({"entries":[{"x":[],"y":[]}]});
    assert!(PickIndex::new(&empty).is_none());
    assert!(paint::pick(
        &empty,
        [0., 1., 0., 1.],
        [0., 0., 100., 100.],
        [0., 100.],
        10.
    )
    .is_none());
}

#[test]
fn index_threshold_gaps_degenerate_views_and_full_resolution() {
    for n in [255, 256, 4096] {
        for kind in 0..6 {
            // Formula edge coverage; exact NumPy random recipe was verified by the former tools/equivalence workspace (see git history at c9d18d6).
            let x: Vec<_> = (0..n)
                .map(|i| match kind {
                    1 => 0.,
                    2 => 1e12 + i as f64 * 0.01,
                    _ => i as f64,
                })
                .collect();
            let y: Vec<_> = (0..n)
                .map(|i| if kind == 3 { 0. } else { (i as f64).sin() })
                .collect();
            let mut req = json!({"entries":[{"x":x,"y":y},{"x":x.iter().rev().collect::<Vec<_>>(),"y":y.iter().rev().collect::<Vec<_>>()}]});
            if kind == 4 {
                for i in (0..n).step_by(7) {
                    req["entries"][0]["x"][i] = Value::Null;
                }
            }
            if kind == 0 {
                // Threshold counts points across both series.
                assert_eq!(PickIndex::new(&req).is_some(), n * 2 >= 256);
            }
            for d in [
                [0., n as f64, -1., 1.],
                [1., -1., n as f64, 0.],
                [0., 1e-15, 0., 1e-15],
                [1e12, 1e12 + 50., -1., 1.],
            ] {
                for r in [
                    [40., 20., 760., 500.],
                    [0., 0., -760., 250.],
                    [100., -20., 0., 500.],
                ] {
                    for radius in [0., 1., 10., 50., -10., 1000.] {
                        check(&req, d, r, [300., 200.], radius);
                    }
                }
            }
        }
    }
    let x: Vec<_> = (0..100_001).map(|i| i as f64).collect();
    let req = json!({"entries":[{"x":x,"y":vec![0.;100_001]}]});
    let h = PickIndex::new(&req)
        .unwrap()
        .pick(
            &req,
            [0., 100_000., 0., 1.],
            [0., 0., 100_000., 100.],
            [100_000., 100.],
            0.,
        )
        .unwrap();
    assert_eq!(h.1, 100_000);
}

#[test]
fn known_coordinate_pixels_and_invalid_domains() {
    for log in [false, true] {
        for reverse in [false, true] {
            let p:Projection=serde_json::from_value(json!({"rect":[40,20,600,400],"domain":if log {[0.,6.,0.,9.]} else {[1e9,1e9+10.,-30.,60.]},
            "log_x":log,"log_y":log,"reverse_x":reverse,"reverse_y":reverse})).unwrap();
            let point = if log { [100., 10000.] } else { [1e9 + 3., 12.] };
            let normalized = match (log, reverse) {
                (true, true) => [2. / 3., 4. / 9.],
                (true, false) => [1. / 3., 5. / 9.],
                (false, true) => [0.7, 42. / 90.],
                (false, false) => [0.3, 48. / 90.],
            };
            let pixel = p.map(point, false).unwrap();
            for (actual, expected) in pixel
                .into_iter()
                .zip([40. + 600. * normalized[0], 20. + 400. * normalized[1]])
            {
                assert!((actual - expected).abs() < 1e-10);
            }
            let back = p.map(pixel, true).unwrap();
            for i in 0..2 {
                assert!((back[i] - point[i]).abs() <= point[i].abs().max(1.) * 1e-12);
            }
        }
    }
    for (rect, domain) in [
        ([0., 0., 0., 100.], [0., 1., 0., 1.]),
        ([0., 0., 100., 100.], [0., 0., 0., 1.]),
        ([0., 0., 100., 100.], [-1e308, 1e308, 0., 1.]),
    ] {
        let p: Projection = serde_json::from_value(json!({"rect":rect,"domain":domain})).unwrap();
        assert_eq!(
            p.validate().unwrap_err().to_string(),
            "Invalid CarbonPlot coordinate domain or viewport."
        );
    }
}

#[test]
fn heatmap_empty_edges_gaps_reverse_painter_order() {
    for shape in [[0, 5], [5, 0], [0, 0]] {
        assert!(
            paint::carbon_plot_heatmap_pick_cells([0., 0., 100., 100.], shape, [20., 20.])
                .is_empty()
        );
    }
    for [rows, cols] in [[3, 4], [13, 17], [100, 1000]] {
        let r = [40., 20., 600., 400.];
        let w = r[2] / cols as f64;
        let h = r[3] / rows as f64;
        for reverse in [false, true] {
            let occupied = |row: usize, col: usize| {
                let (row, col) = if reverse {
                    (rows - 1 - row, cols - 1 - col)
                } else {
                    (row, col)
                };
                (row + col) % 7 != 0
            };
            let contains = |row: usize, col: usize, p: [f64; 2]| {
                let x = r[0] + col as f64 * w;
                let y = r[1] + row as f64 * h;
                p[0] >= x && p[0] <= x + w && p[1] >= y && p[1] <= y + h
            };
            let mut points = vec![[-1., -1.], [760., 500.], [340., 220.]];
            for i in 0..30 {
                let row = i % rows;
                let col = (i * 31) % cols;
                let x = r[0] + col as f64 * w;
                let y = r[1] + row as f64 * h;
                points.extend([
                    [x + w / 2., y + h / 2.],
                    [x, y],
                    [x + w, y + h],
                    [x.next_down(), y + h / 2.],
                    [x.next_up(), y + h / 2.],
                ]);
            }
            for p in points {
                let expected = (0..rows).rev().find_map(|row| {
                    (0..cols)
                        .rev()
                        .find(|&col| occupied(row, col) && contains(row, col, p))
                        .map(|col| (row, col))
                });
                let actual = paint::carbon_plot_heatmap_pick_cells(r, [rows, cols], p)
                    .into_iter()
                    .find(|&(row, col)| occupied(row, col) && contains(row, col, p));
                assert_eq!(actual, expected);
            }
        }
    }
}

#[test]
fn heatmap_ties_even_nonfinite_and_worker_bytes() {
    let cells = vec![vec![
        Some(0.),
        Some(0.5),
        Some(1.),
        None,
        Some(f64::NAN),
        Some(f64::INFINITY),
    ]];
    assert_eq!(
        paint::heatmap_colors(&cells, &[[0, 255, 10], [1, 0, 11]], [0., 1.], false).0[0],
        vec![
            Some(0xff00ff0a),
            Some(0xff00800a),
            Some(0xff01000b),
            None,
            None,
            None
        ]
    );
    for stops in [vec![], vec![[18, 86, 171]]] {
        let out = paint::heatmap_colors(&cells, &stops, [1., 1.], false);
        assert_eq!(out.0[0][0], out.0[0][2]);
    }
    let cells: Vec<Vec<_>> = (0..257)
        .map(|r| {
            (0..389)
                .map(|c| Some((r * 389 + c) as f64 / 100. - 20.))
                .collect()
        })
        .collect();
    let run = || {
        serde_json::to_string(&[false, true].map(|log| {
            paint::heatmap_colors(
                &cells,
                &[[0, 12, 255], [111, 245, 0], [255, 0, 155]],
                [-20., 1000.],
                log,
            )
        }))
        .unwrap()
    };
    let expected = run();
    for workers in [1, 2, 4] {
        assert_eq!(Executor::new(workers).unwrap().install(run), expected);
    }
}

#[test]
fn marker_selection_and_neutral_path_gaps() {
    let req = json!({"config":{"plot_type":0},"entries":[{"x":[0,1,2,3,4,5,6,7,8,9,10],"y":[0,1,2,3,4,5,6,7,8,9,10],"style":{"marker":{"shape":"square","count":3}}}]});
    let d = [0., 10., 0., 10.];
    let r = [0., 0., 10., 10.];
    assert_eq!(
        paint::marker_points(&req, 0, d, r, None),
        ("square".into(), vec![0., 10., 5., 5., 10., 0.])
    );
    let points = [
        Some([0., 0.]),
        Some([1., 1.]),
        None,
        Some([2., 2.]),
        Some([3., 3.]),
        Some([3., 3.]),
    ];
    let (elements, last) = paint::path_elements(points.into_iter(), d, r);
    assert_eq!(
        elements.iter().map(|p| p.0).collect::<Vec<_>>(),
        vec![0, 1, 0, 1]
    );
    assert_eq!(last, 2);
    assert_eq!(paint::DENSE_STAMP_MIN_MARKERS, 100_000);
}
