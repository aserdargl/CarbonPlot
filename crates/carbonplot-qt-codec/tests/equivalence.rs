//! Source oracle: independently extracted, hash-checked original functions.
#[path = "../../../tools/equivalence/src/stage4b_original.rs"]
#[allow(clippy::chunks_exact_to_as_chunks)] // Preserve the frozen source.
mod original;
use carbonplot_core::{layout::LayoutCore, paint::PathTileIndex};
use carbonplot_qt_codec as codec;
use serde_json::json;

fn template(shape: &str) -> Vec<u8> {
    let mut out = vec![0; 32];
    out[..4].copy_from_slice(b"QPIC");
    out[6..12].copy_from_slice(&[0, 23, 0, 0, 30, 4]);
    out[28..32].copy_from_slice(&2_u32.to_be_bytes());
    let vertices = match shape {
        "triangle" => vec![[0., -2.5], [2.5, 2.5], [-2.5, 2.5]],
        "diamond" => vec![[0., -2.5], [2.5, 0.], [0., 2.5], [-2.5, 0.]],
        _ => vec![
            [-2.5, -2.5],
            [2.5, -2.5],
            [2.5, 2.5],
            [-2.5, 2.5],
            [-2.5, -2.5],
        ],
    };
    let mut payload = Vec::new();
    let opcode = match shape {
        "circle" => {
            for v in [-2.5_f64, -2.5, 5., 5.] {
                payload.extend(v.to_be_bytes());
            }
            7
        }
        "square" => {
            payload.extend(5_u32.to_be_bytes());
            for (i, p) in vertices.iter().enumerate() {
                payload.extend((if i == 0 { 0_u32 } else { 1 }).to_be_bytes());
                for v in p {
                    payload.extend(f64::to_be_bytes(*v));
                }
            }
            payload.extend([0; 8]);
            25
        }
        _ => {
            payload.extend((vertices.len() as u32).to_be_bytes());
            for p in vertices {
                for v in p {
                    payload.extend(f64::to_be_bytes(v));
                }
            }
            payload.push(1);
            13
        }
    };
    out.extend([opcode, payload.len() as u8]);
    out.extend(payload);
    out.extend([31, 0]);
    out
}

pub fn run() {
    let mut state = 0x434152424f4e0004_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut comparisons = 0;
    for round in 0..2048 {
        let d = [-10., 10., -20., 20.];
        let r = [13.25, -2.5, 760., 500.];
        let points: Vec<_> = (0..64)
            .map(|i| {
                let x = (next() % 4000) as f64 / 100. - 20.;
                let y = (next() % 8000) as f64 / 100. - 40.;
                if i % 11 == 0 {
                    None
                } else {
                    Some([x, y])
                }
            })
            .collect();
        assert_eq!(
            codec::typed_path(&points, d, r),
            original::typed_path(&points, d, r)
        );
        assert_eq!(
            codec::encode_path(points.iter().copied(), d, r),
            original::typed_path(&points, d, r)
        );
        assert_eq!(
            codec::clipped_typed_path(&points, d, r, 10.),
            original::clipped_typed_path(&points, d, r, 10.)
        );
        let json = serde_json::json!(points);
        assert_eq!(codec::path(&json, d, r), original::path(&json, d, r));
        comparisons += 4;
        let centers: Vec<_> = (0..32).map(|_| (next() % 100_000) as f64 / 17.).collect();
        for shape in ["circle", "square", "diamond", "triangle"] {
            let t = template(shape);
            let a = codec::marker_picture(&t, &centers, shape);
            assert!(a.is_some());
            assert_eq!(a, original::marker_picture(&t, &centers, shape));
            comparisons += 1;
            let mut broken = t;
            let at = next() as usize % broken.len();
            broken[at] ^= 0xff;
            assert_eq!(
                codec::marker_picture(&broken, &centers, shape),
                original::marker_picture(&broken, &centers, shape)
            );
            comparisons += 1;
        }
        if round < 64 {
            let dense: Vec<_> = (0..10_500)
                .map(|i| {
                    if i % 97 == 0 {
                        None
                    } else {
                        Some([i as f64 / 500. - 10., (next() % 4000) as f64 / 100. - 20.])
                    }
                })
                .collect();
            let dpr = [1., 1.25, 1.5, 2.][round % 4];
            assert_eq!(
                codec::tiles(&dense, d, r, dpr, 10.),
                original::tiles(&dense, d, r, dpr, 10.)
            );
            let index = PathTileIndex::new(&dense).unwrap();
            assert_eq!(
                codec::indexed_tiles(&dense, Some(&index), d, r, dpr, 10.),
                original::tiles(&dense, d, r, dpr, 10.)
            );
            comparisons += 2;
            let mut reverse = dense;
            reverse.reverse();
            assert_eq!(
                codec::tiles(&reverse, d, r, dpr, 10.),
                original::tiles(&reverse, d, r, dpr, 10.)
            );
            comparisons += 1;
        }
    }
    // Empty, duplicate moves, signed zero, raw nonfinite and payload bits.
    for points in [
        vec![],
        vec![Some([-0., 0.]), None, Some([0., -0.])],
        vec![
            Some([f64::NAN, f64::INFINITY]),
            Some([f64::NEG_INFINITY, -0.]),
        ],
    ] {
        assert_eq!(
            codec::typed_path(&points, [0., 1., 0., 1.], [0., 0., 1., 1.]),
            original::typed_path(&points, [0., 1., 0., 1.], [0., 0., 1., 1.])
        );
        comparisons += 1;
    }
    for dpr in [0., -1., f64::NAN, f64::INFINITY] {
        assert_eq!(
            codec::tiles(&[], [0.; 4], [0.; 4], dpr, 0.),
            original::tiles(&[], [0.; 4], [0.; 4], dpr, 0.)
        );
        comparisons += 1;
    }
    println!("PASS: seed=0x434152424f4e0004; {comparisons} exact byte/Option comparisons; zero mismatches");
}

#[test]
fn source_byte_equivalence() {
    run();
}

#[test]
fn retained_tile_index_preserves_duplicates_and_large_origins_across_source_changes() {
    let origin = 1e15;
    let mut x: Vec<_> = (0..12_000).map(|i| origin + i as f64 / 8.).collect();
    let y: Vec<_> = (0..x.len()).map(|i| (i as f64 / 8.).sin()).collect();
    let mut layout = LayoutCore::new();
    for sorted in [true, false, true] {
        let request = json!({"config": {"plot_type": 2}, "entries": [{
            "id": "trace", "name": "A", "x": x, "y": y,
        }]});
        layout.main_plot_render_snapshot(request).unwrap();
        let points = layout.main_native_path(0).unwrap();
        let index = layout.main_tile_index(0);
        assert_eq!(index.is_some(), sorted);
        for d in [
            [origin, origin + 1_500., -1., 1.],
            [origin + 48., origin + 48.25, -1., 1.],
        ] {
            for width in [760., -760., 0.] {
                let plot = [13.25, 20., width, 400.];
                for dpr in [1., 1.25, 1.5, 2.] {
                    assert_eq!(
                        codec::indexed_tiles(points, index, d, plot, dpr, 8.25),
                        original::tiles(points, d, plot, dpr, 8.25)
                    );
                }
            }
        }
        // Same-sized inputs can replace their order. Equal source coordinates
        // remain adjacent once the reversed pair is restored.
        x.swap(99, 100);
        x[200] = x[199];
    }
}
