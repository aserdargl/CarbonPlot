#![forbid(unsafe_code)]
#![allow(dead_code)]
#[path = "stage3a_original_coordinates.rs"]
mod carbon_plot_coordinates;
#[path = "stage3a_original_paint.rs"]
mod carbon_plot_paint;
#[path = "stage3a_original_labels.rs"]
mod original_labels;
#[path = "stage3a_original_navigation.rs"]
mod original_navigation;
#[path = "stage3a_original_picking.rs"]
mod original_picking;
use carbonplot_core::{coordinates, labels, navigation, paint, picking};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const PINNED_INPUT_SHA256: &str = "b19cb96e558d6f60e6224b868d204d0b44296eb513d77d62d539055c8bad6d4d";

fn bits(p: Option<[f64; 2]>) -> Option<[u64; 2]> {
    p.map(|p| p.map(f64::to_bits))
}
fn hit(p: Option<(usize, usize, f64, f64, f64, f64)>) -> Option<(usize, usize, [u64; 4])> {
    p.map(|p| (p.0, p.1, [p.2, p.3, p.4, p.5].map(f64::to_bits)))
}
fn bounds(p: Option<[f64; 4]>) -> Option<[u64; 4]> {
    p.map(|p| p.map(f64::to_bits))
}
fn rng(s: &mut u64) -> u64 {
    *s ^= *s << 13;
    *s ^= *s >> 7;
    *s ^= *s << 17;
    *s
}
fn value(s: &mut u64) -> f64 {
    (rng(s) % 200001) as f64 / 100. - 1000.
}
fn main() {
    let mut args = std::env::args_os().skip(1);
    let first = args.next().expect("usage: stage3a [--pinned] INPUT.json");
    let pinned = first == "--pinned";
    let inputs = if pinned {
        args.next().expect("missing pinned input path")
    } else {
        first
    };
    let bytes = std::fs::read(&inputs).expect("could not read Stage 3a inputs");
    if pinned {
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            PINNED_INPUT_SHA256,
            "Stage 3a reference input SHA-256 differs"
        );
    }
    let cases: Value = serde_json::from_slice(&bytes).unwrap();
    let cases = cases.as_array().unwrap();
    let mut queries = 0;
    for case in cases {
        let req = &case["request"];
        let index = picking::PickIndex::new(req);
        let original = original_picking::PickIndex::new(req);
        assert_eq!(index.is_some(), original.is_some());
        for q in case["queries"].as_array().unwrap() {
            let d = serde_json::from_value(q[0].clone()).unwrap();
            let r = serde_json::from_value(q[1].clone()).unwrap();
            let p = serde_json::from_value(q[2].clone()).unwrap();
            let radius = q[3].as_f64().unwrap();
            let scan = carbon_plot_paint::pick(req, d, r, p, radius);
            let actual = index.as_ref().map_or_else(
                || paint::pick(req, d, r, p, radius),
                |i| i.pick(req, d, r, p, radius),
            );
            let expected = original
                .as_ref()
                .map_or(scan, |i| i.pick(req, d, r, p, radius));
            assert_eq!(hit(actual), hit(expected));
            assert_eq!(hit(actual), hit(scan));
            assert_eq!(
                serde_json::to_string(&actual).unwrap(),
                serde_json::to_string(&expected).unwrap()
            );
            queries += 1;
        }
    }
    let mut seed = 0x434152424f4e0003;
    for n in 0..2048 {
        let flags = n % 32;
        let projection = json!({"rect":[40.,20.,600.,400.],"domain": if flags&1==0 { [1e9,1e9+10.,-30.,60.] } else { [0.,6.,0.,9.] },
            "log_x":flags&1!=0,"log_y":flags&1!=0,"reverse_x":flags&2!=0,"reverse_y":flags&4!=0,
            "y_break": if flags&8!=0 && flags&1==0 { json!({"start":0.,"end":20.,"lower_fraction":0.45,"gap_fraction":0.1}) } else { Value::Null }});
        let a: coordinates::Projection = serde_json::from_value(projection.clone()).unwrap();
        let b: carbon_plot_coordinates::Projection = serde_json::from_value(projection).unwrap();
        assert_eq!(a.validate().map_err(|e| e.to_string()), b.validate());
        let p = [value(&mut seed), value(&mut seed)];
        for reverse in [false, true] {
            assert_eq!(bits(a.map(p, reverse)), bits(b.map(p, reverse)));
            assert_eq!(
                serde_json::to_string(&a.map(p, reverse)).unwrap(),
                serde_json::to_string(&b.map(p, reverse)).unwrap()
            );
        }
        let corners = [p, [value(&mut seed), value(&mut seed)]];
        assert_eq!(
            navigation::box_bounds(a, corners)
                .map(bounds)
                .map_err(|e| e.to_string()),
            original_navigation::box_bounds(b, corners).map(bounds)
        );
        let series =
            json!({"name":n.to_string(),"x_sheet":"x","y_range":[0,n,3,n],"pivot":{"a":1}});
        assert_eq!(
            coordinates::series_identity("g", &series),
            carbon_plot_coordinates::series_identity("g", &series)
        );
        let markers: Vec<_> = (0..32)
            .map(|_| [value(&mut seed), value(&mut seed)])
            .collect();
        let candidates: Vec<_> = markers
            .iter()
            .enumerate()
            .map(|(i, p)| (p[0], p[1], (i % 3).to_string(), 20. + i as f64))
            .collect();
        let x = labels::layout(markers.clone(), candidates.clone(), [0., 0., 600., 400.]);
        let y = original_labels::layout(markers, candidates, [0., 0., 600., 400.]);
        assert_eq!(
            x.iter()
                .map(|(i, r)| (*i, r.map(f64::to_bits)))
                .collect::<Vec<_>>(),
            y.iter()
                .map(|(i, r)| (*i, r.map(f64::to_bits)))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            serde_json::to_string(&x).unwrap(),
            serde_json::to_string(&y).unwrap()
        );
        let cells: Vec<Vec<_>> = (0..4)
            .map(|_| {
                (0..17)
                    .map(|_| Some(f64::from_bits(rng(&mut seed))))
                    .collect()
            })
            .collect();
        let stops: Vec<_> = (0..n % 5)
            .map(|_| std::array::from_fn(|_| rng(&mut seed) as u8))
            .collect();
        let limits = [value(&mut seed), value(&mut seed)];
        let x = paint::heatmap_colors(&cells, &stops, limits, n % 2 == 0);
        let y = carbon_plot_paint::heatmap_colors(&cells, &stops, limits, n % 2 == 0);
        assert_eq!(&x.0, &y.0);
        assert_eq!(x.1.map(f64::to_bits), y.1.map(f64::to_bits));
        assert_eq!(
            serde_json::to_string(&x).unwrap(),
            serde_json::to_string(&y).unwrap()
        );
        let r = [0., 0., 600., 400.];
        let d = [-1000., 1000., -1000., 1000.];
        assert_eq!(
            paint::carbon_plot_heatmap_pick_cells(r, [13, 17], p),
            carbon_plot_paint::carbon_plot_heatmap_pick_cells(r, [13, 17], p)
        );
        let req = json!({"config":{"plot_type":n%10},"entries":[{"x":[0,null,1,2,3],"y":[3,2,1,0,4],"style":{"marker":{"shape":if n%2==0 {"none"} else {"square"},"count":n%7}}}]});
        let x = paint::marker_points(&req, 0, d, r, Some(10.));
        let y = carbon_plot_paint::marker_points(&req, 0, d, r, Some(10.));
        assert_eq!(x.0, y.0);
        assert_eq!(
            x.1.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            y.1.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        let points: Vec<_> = (0..32)
            .map(|i| {
                if i % 7 == 0 {
                    None
                } else {
                    Some([value(&mut seed), value(&mut seed)])
                }
            })
            .collect();
        let x = paint::path_elements(points.iter().copied(), d, r);
        let y = carbon_plot_paint::path_elements(points.iter().copied(), d, r);
        assert_eq!(x.1, y.1);
        assert_eq!(
            x.0.iter()
                .map(|(k, p)| (*k, p.map(f64::to_bits)))
                .collect::<Vec<_>>(),
            y.0.iter()
                .map(|(k, p)| (*k, p.map(f64::to_bits)))
                .collect::<Vec<_>>()
        );
        for points in [points.clone(), {
            let mut p = points;
            p.sort_by(|a, b| a.unwrap_or([0.; 2])[0].total_cmp(&b.unwrap_or([0.; 2])[0]));
            p
        }] {
            assert_eq!(
                paint::clipped_points(&points, d, r, 10.)
                    .iter()
                    .copied()
                    .map(bits)
                    .collect::<Vec<_>>(),
                carbon_plot_paint::clipped_points(&points, d, r, 10.)
                    .iter()
                    .copied()
                    .map(bits)
                    .collect::<Vec<_>>()
            );
        }
        let sprite: Vec<_> = (0..16).map(|_| rng(&mut seed) as u8).collect();
        assert_eq!(
            paint::stamp_markers(&[p[0], p[1], 1., 1.], &sprite, 2, 2, [0., 0.], 8, 8, 1.5),
            carbon_plot_paint::stamp_markers(
                &[p[0], p[1], 1., 1.],
                &sprite,
                2,
                2,
                [0., 0.],
                8,
                8,
                1.5
            )
        );
    }
    for text in [
        "{}",
        "null",
        "{",
        "{\"rect\":[0,0,0,100],\"domain\":[0,1,0,1]}",
    ] {
        let expected = serde_json::from_str::<carbon_plot_coordinates::Projection>(text)
            .map_err(|e| format!("Invalid CarbonPlot projection: {e}"))
            .and_then(|p| original_navigation::box_bounds(p, [[0., 0.], [100., 100.]]));
        assert_eq!(
            navigation::carbon_plot_box_zoom(text, [[0., 0.], [100., 100.]])
                .map(bounds)
                .map_err(|e| e.to_string()),
            expected.map(bounds)
        );
    }
    println!("PASS: {} picking datasets; {queries} indexed/original/scan queries; seed=0x434152424f4e0003; 2048 coordinate/navigation/identity/label/heatmap/marker/path/stamp rounds; 4 JSON error cases; zero bit/string/byte mismatches", cases.len());
}
