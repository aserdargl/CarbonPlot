// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_labels.rs:1-117
// Source file SHA-256: 283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f
//! Exact legacy label placement, with native screen-space marker lookup.
use std::collections::{HashMap, HashSet};

type Rect = [f64; 4]; // x, y, width, height, matching QRectF arithmetic
const CELL: f64 = 32.0;
const DENSE_CELL: f64 = 8.0;
const DENSE_MARKER_COUNT: usize = 100_000;

fn intersects(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}
fn cell(x: f64, y: f64, size: f64) -> (i64, i64) {
    ((x / size).floor() as i64, (y / size).floor() as i64)
}
fn rounded_bits(value: f64) -> u64 {
    let rounded = value.round_ties_even();
    if rounded == 0.0 {
        0
    } else {
        rounded.to_bits()
    }
}

pub fn layout(
    markers: Vec<[f64; 2]>,
    candidates: Vec<(f64, f64, String, f64)>,
    plot: Rect,
) -> Vec<(usize, Rect)> {
    let cell_size = if markers.len() >= DENSE_MARKER_COUNT {
        DENSE_CELL
    } else {
        CELL
    };
    layout_in_grid(markers, candidates, plot, cell_size)
}

fn layout_in_grid(
    markers: Vec<[f64; 2]>,
    candidates: Vec<(f64, f64, String, f64)>,
    plot: Rect,
    cell_size: f64,
) -> Vec<(usize, Rect)> {
    let mut grid = HashMap::<(i64, i64), Vec<[f64; 2]>>::new();
    for point in &markers {
        grid.entry(cell(point[0], point[1], cell_size))
            .or_default()
            .push(*point);
    }
    let mut order: Vec<_> = candidates.iter().enumerate().collect();
    // Stable, like Python sorted; signed zero compares equal.
    order.sort_by(|(_, a), (_, b)| {
        a.1.partial_cmp(&b.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
    });
    let mut seen = HashSet::new();
    let mut placed: Vec<(usize, Rect)> = Vec::new();
    for (index, (x, y, text, width)) in order {
        if !seen.insert((rounded_bits(*x), rounded_bits(*y), text.as_str())) {
            continue;
        }
        let height = 13.0;
        for (dx, dy) in [
            (0.0, -13.0),
            (0.0, 12.0),
            (width * 0.5 + 7.0, -4.0),
            (-(width * 0.5 + 7.0), -4.0),
        ] {
            let rect = [x + dx - width * 0.5, y + dy - height * 0.5, *width, height];
            if rect[1] < plot[1] - 10.0 || rect[1] + rect[3] > plot[1] + plot[3] + 2.0 {
                continue;
            }
            if placed
                .iter()
                .any(|(_, previous)| intersects(rect, *previous))
            {
                continue;
            }
            // QRectF.adjusted(-2, -1, 2, 1).contains is inclusive.
            let left = rect[0] - 2.0;
            let top = rect[1] - 1.0;
            let right = left + (rect[2] + 2.0 - (-2.0));
            let bottom = top + (rect[3] + 1.0 - (-1.0));
            let collides = |point: &[f64; 2]| {
                (point[0] - x).powi(2) + (point[1] - y).powi(2) > 4.0
                    && point[0] >= left
                    && point[0] <= right
                    && point[1] >= top
                    && point[1] <= bottom
            };
            let (x0, y0) = cell(left, top, cell_size);
            let (x1, y1) = cell(right, bottom, cell_size);
            let cells = (i128::from(x1) - i128::from(x0) + 1)
                .checked_mul(i128::from(y1) - i128::from(y0) + 1)
                .unwrap_or(i128::MAX);
            let blocked = if !(0..=4096).contains(&cells) {
                markers.iter().any(collides)
            } else {
                (x0..=x1).any(|cx| {
                    (y0..=y1).any(|cy| {
                        grid.get(&(cx, cy))
                            .is_some_and(|points| points.iter().any(collides))
                    })
                })
            };
            if !blocked {
                placed.push((index, rect));
                break;
            }
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_duplicates_and_nearby_marker_exemption() {
        let result = layout(
            vec![[50., 50.], [50., 50.]],
            vec![(50., 50., "a".into(), 20.), (50., 50., "a".into(), 20.)],
            [0., 0., 100., 100.],
        );
        assert_eq!(result, vec![(0, [40., 30.5, 20., 13.])]);
    }
    #[test]
    fn signed_zero_and_half_even_keys_match_python() {
        assert_eq!(rounded_bits(-0.), rounded_bits(0.));
        assert_eq!(rounded_bits(0.5), rounded_bits(0.));
        assert_eq!(rounded_bits(1.5), rounded_bits(2.));
    }

    #[test]
    fn smaller_cells_preserve_exact_label_placement_in_dense_scenes() {
        let markers: Vec<_> = (0..DENSE_MARKER_COUNT)
            .map(|i| {
                let x = (i % 8192) as f64 / 32.;
                let y = (x / 20.).sin() * 52. + (i / 8192) as f64 * 0.25;
                [x - 8., y + 64.]
            })
            .collect();
        let mut candidates: Vec<_> = markers
            .iter()
            .enumerate()
            .map(|(i, &[x, y])| (x, y, (i % 127).to_string(), 18. + (i % 9) as f64))
            .collect();
        // An inclusive cell edge, the nearby-marker exemption, duplicate text,
        // clipped candidates and the oversized-query fallback all stay exact.
        candidates.extend([
            (8., 8., "edge".into(), 16.),
            (8., 8., "edge".into(), 16.),
            (16., 8., "wide".into(), 1e8),
            (0., -32., "clipped".into(), 32.),
        ]);
        let plot = [-16., -16., 300., 160.];
        let reference = layout_in_grid(markers.clone(), candidates.clone(), plot, CELL);
        assert!(!reference.is_empty());
        assert_eq!(layout(markers, candidates, plot), reference);
    }
}
