#![allow(
    clippy::type_complexity,
    clippy::too_many_arguments,
    clippy::manual_is_multiple_of,
    clippy::needless_range_loop,
    clippy::identity_op,
    clippy::items_after_test_module
)]
use serde_json::Value;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:4-30
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
/// Candidate visual cells in reverse painter order. Search the actual floating
/// start coordinates, not a rounded division: shared edges select the last
/// occupied cell exactly as QRectF's inclusive containment replay does.
pub fn carbon_plot_heatmap_pick_cells(
    plot: [f64; 4],
    shape: [usize; 2],
    position: [f64; 2],
) -> Vec<(usize, usize)> {
    if shape.contains(&0)
        || plot.iter().chain(position.iter()).any(|v| !v.is_finite())
        || plot[2] <= 0.
        || plot[3] <= 0.
    {
        return Vec::new();
    }
    fn last_start(origin: f64, step: f64, count: usize, coordinate: f64) -> Option<usize> {
        let (mut low, mut high) = (0, count);
        while low < high {
            let mid = low + (high - low) / 2;
            if origin + mid as f64 * step <= coordinate {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low.checked_sub(1)
    }
    let row = last_start(plot[1], plot[3] / shape[0] as f64, shape[0], position[1]);
    let column = last_start(plot[0], plot[2] / shape[1] as f64, shape[1], position[0]);
    let (Some(row), Some(column)) = (row, column) else {
        return Vec::new();
    };
    let mut result = Vec::with_capacity(4);
    for r in (row.saturating_sub(1)..=row).rev() {
        for c in (column.saturating_sub(1)..=column).rev() {
            result.push((r, c));
        }
    }
    result
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:45-80
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn heatmap_colors(
    cells: &[Vec<Option<f64>>],
    stops: &[[u8; 3]],
    limits: [f64; 2],
    logarithmic: bool,
) -> (Vec<Vec<Option<u32>>>, [f64; 2]) {
    let use_log = logarithmic && limits[1] > 0.;
    let (low, high) = if use_log {
        let mut positive = cells
            .iter()
            .flatten()
            .flatten()
            .copied()
            .filter(|v| *v > 0.);
        if let Some(first) = positive.next() {
            let (lo, hi) = positive.fold((first, first), |(lo, hi), v| (lo.min(v), hi.max(v)));
            (lo.log10(), hi.log10())
        } else {
            (0., 1.)
        }
    } else {
        (limits[0], limits[1])
    };
    let denominator = (high - low).max(1e-9);
    let colors = cells
        .iter()
        .map(|row| {
            row.iter()
                .map(|value| {
                    let value = (*value).filter(|v| v.is_finite())?;
                    let t = if use_log {
                        if value > 0. {
                            (value.log10() - low) / denominator
                        } else {
                            0.
                        }
                    } else {
                        (value - low) / denominator
                    };
                    let rgb = match stops.len() {
                        0 => [2, 132, 199],
                        1 => stops[0],
                        count => {
                            // Python min(1, NaN) returns 1; retain its clamp behavior.
                            let clamped = if t.is_nan() { 1. } else { t.clamp(0., 1.) };
                            let scaled = clamped * (count - 1) as f64;
                            let index = (scaled.floor() as usize).min(count - 2);
                            let fraction = scaled - index as f64;
                            std::array::from_fn(|channel| {
                                let a = stops[index][channel] as f64;
                                let b = stops[index + 1][channel] as f64;
                                (a + (b - a) * fraction).round_ties_even() as u8
                            })
                        }
                    };
                    Some(
                        0xff00_0000
                            | ((rgb[0] as u32) << 16)
                            | ((rgb[1] as u32) << 8)
                            | rgb[2] as u32,
                    )
                })
                .collect()
        })
        .collect();
    (colors, [low, high])
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:184-189
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn mapped(x: f64, y: f64, d: [f64; 4], r: [f64; 4]) -> [f64; 2] {
    [
        r[0] + ((x - d[0]) / (d[1] - d[0]).max(1e-12)) * r[2],
        (r[1] + r[3]) - ((y - d[2]) / (d[3] - d[2]).max(1e-12)) * r[3],
    ]
}

pub const MIN_TILE_POINTS: usize = 10_000;

/// Source rows in X order, for lines already sorted by the caller. A line
/// without gaps needs only its length. The geometry remains in the owning path.
pub struct PathTileIndex {
    source_rows: Option<Vec<usize>>,
    len: usize,
}

impl PathTileIndex {
    pub fn new(points: &[Option<[f64; 2]>]) -> Option<Self> {
        if points.len() < MIN_TILE_POINTS {
            return None;
        }
        let mut source_rows: Option<Vec<usize>> = None;
        let mut previous = f64::NEG_INFINITY;
        for (row, point) in points.iter().enumerate() {
            if let Some([x, _]) = *point {
                if !x.is_finite() || x < previous {
                    return None;
                }
                previous = x;
                if let Some(rows) = &mut source_rows {
                    rows.push(row);
                }
            } else if source_rows.is_none() {
                source_rows = Some((0..row).collect());
            }
        }
        let len = source_rows.as_ref().map_or(points.len(), Vec::len);
        (len > 0).then_some(Self { source_rows, len })
    }

    pub fn source_count(&self) -> usize {
        self.len
    }

    pub fn source_row(&self, ordinal: usize) -> usize {
        self.source_rows
            .as_ref()
            .map_or(ordinal, |rows| rows[ordinal])
    }
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:205-252
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
/// Omit only segments whose X extent misses the padded viewport.
/// Keep original endpoints (including crossings), ordering and NaN breaks.
/// The caller restricts this to unfilled solid screen lines: dash phase and
/// vector exports must retain the original complete path.
pub fn clipped_points(
    points: &[Option<[f64; 2]>],
    d: [f64; 4],
    r: [f64; 4],
    margin: f64,
) -> Vec<Option<[f64; 2]>> {
    // Re-entering paths can change Qt's stroke rasterization when split, even
    // for geometrically identical visible segments. Keep that exact full path.
    let mut last_x = None;
    for point in points {
        match point {
            Some([x, _]) => {
                if last_x.is_some_and(|previous| *x < previous) {
                    return points.to_vec();
                }
                last_x = Some(*x);
            }
            None => last_x = None,
        }
    }
    let left = r[0] - margin;
    let right = r[0] + r[2] + margin;
    let mut visible = Vec::new();
    let mut previous: Option<([f64; 2], [f64; 2])> = None;
    let mut connected = false;
    for point in points {
        let Some(point) = *point else {
            previous = None;
            connected = false;
            continue;
        };
        let screen = mapped(point[0], point[1], d, r);
        if let Some((before, p)) = previous {
            let intersects = p[0].min(screen[0]) <= right && p[0].max(screen[0]) >= left;
            if intersects {
                if !connected {
                    visible.push(None);
                    visible.push(Some(before));
                }
                visible.push(Some(point));
            }
            connected = intersects;
        }
        previous = Some((point, screen));
    }
    visible
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:253-279
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn path_elements(
    points: impl Iterator<Item = Option<[f64; 2]>>,
    d: [f64; 4],
    r: [f64; 4],
) -> (Vec<(i32, [f64; 2])>, usize) {
    let mut elements: Vec<(i32, [f64; 2])> = Vec::new();
    let mut connected = false;
    let mut last_move = 0;
    for point in points {
        let Some([x, y]) = point else {
            connected = false;
            continue;
        };
        let position = mapped(x, y, d, r);
        if connected && elements.last().is_some_and(|p| p.1 == position) {
            continue;
        }
        if !connected && elements.last().is_some_and(|p| p.0 == 0) {
            elements.last_mut().unwrap().1 = position;
        } else {
            if !connected {
                last_move = elements.len();
            }
            elements.push((if connected { 1 } else { 0 }, position));
        }
        connected = true;
    }
    (elements, last_move)
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:294-445
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
/// Series with at least this many markers in view use the sprite stamp path.
/// Smaller series keep the exact recorded-primitive replay.
pub const DENSE_STAMP_MIN_MARKERS: usize = 100_000;

/// Source-over stamp of one premultiplied ARGB32 sprite per marker centre,
/// in marker order, onto a transparent premultiplied layer. Centres snap to
/// whole device pixels; source-over is associative, so compositing the layer
/// afterwards equals stamping directly onto the canvas.
pub fn stamp_markers(
    points: &[f64],
    sprite: &[u8],
    sw: usize,
    sh: usize,
    anchor: [f64; 2],
    width: usize,
    height: usize,
    dpr: f64,
) -> Option<Vec<u8>> {
    if sprite.len() != sw.checked_mul(sh)?.checked_mul(4)?
        || sw == 0
        || sh == 0
        || width == 0
        || height == 0
        || width.checked_mul(height)? > 100_000_000
        || !dpr.is_finite()
        || dpr <= 0.
        || points.len() % 2 != 0
    {
        return None;
    }
    let sprite: Vec<u32> = sprite
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    let mut layer = vec![0_u32; width * height];
    let (w, h) = (width as i64, height as i64);
    for p in points.chunks_exact(2) {
        let x0 = (p[0] * dpr - anchor[0]).round();
        let y0 = (p[1] * dpr - anchor[1]).round();
        if !x0.is_finite() || !y0.is_finite() || x0.abs() > 1e9 || y0.abs() > 1e9 {
            continue;
        }
        let (x0, y0) = (x0 as i64, y0 as i64);
        if x0 >= w || y0 >= h || x0 + sw as i64 <= 0 || y0 + sh as i64 <= 0 {
            continue;
        }
        let (xa, xb) = ((-x0).max(0) as usize, (w - x0).min(sw as i64) as usize);
        for sy in (-y0).max(0) as usize..(h - y0).min(sh as i64) as usize {
            let row = ((y0 + sy as i64) as usize) * width;
            let src = &sprite[sy * sw..(sy + 1) * sw];
            for sx in xa..xb {
                let s = src[sx];
                let a = s >> 24;
                if a == 0 {
                    continue;
                }
                let d = &mut layer[row + (x0 + sx as i64) as usize];
                if a == 255 {
                    *d = s;
                    continue;
                }
                let inv = 255 - a;
                let mut out = 0_u32;
                for shift in [0_u32, 8, 16, 24] {
                    let sc = (s >> shift) & 255;
                    let dc = (*d >> shift) & 255;
                    let v = sc + (dc * inv + 127) / 255;
                    out |= v.min(255) << shift;
                }
                *d = out;
            }
        }
    }
    Some(layer.into_iter().flat_map(u32::to_le_bytes).collect())
}

#[cfg(test)]
mod stamp_tests {
    use super::*;
    #[test]
    fn stamp_composites_in_order_and_clips() {
        // 2x2 sprite: opaque red, half-transparent green.
        let px = [0xFFFF0000_u32, 0x8000_8000, 0, 0xFF0000FF];
        let sprite: Vec<u8> = px.iter().flat_map(|v| v.to_le_bytes()).collect();
        let out = stamp_markers(
            &[1.0, 1.0, -1.0, -1.0, 100.0, 100.0],
            &sprite,
            2,
            2,
            [0.0, 0.0],
            4,
            4,
            1.0,
        )
        .unwrap();
        let l: Vec<u32> = out
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(l[1 * 4 + 1], 0xFFFF0000);
        assert_eq!(l[1 * 4 + 2], 0x8000_8000);
        assert_eq!(l[2 * 4 + 2], 0xFF0000FF);
        assert_eq!(l[0], 0xFF0000FF); // clipped second marker contributes its bottom-right pixel
        assert!(stamp_markers(&[1.0], &sprite, 2, 2, [0.0, 0.0], 4, 4, 1.0).is_none());
    }
}
pub fn marker_points(
    request: &Value,
    series: usize,
    d: [f64; 4],
    r: [f64; 4],
    clip_margin: Option<f64>,
) -> (String, Vec<f64>) {
    let entry = &request["entries"][series];
    let mode = request["config"]["plot_type"].as_i64().unwrap_or(0);
    let shape = entry["style"]["marker"]["shape"].as_str().unwrap_or("none");
    if shape == "none" && !matches!(mode, 1 | 2 | 8) {
        return (shape.into(), vec![]);
    }
    let (Some(xs), Some(ys)) = (entry["x"].as_array(), entry["y"].as_array()) else {
        return (shape.into(), vec![]);
    };
    let count = xs
        .iter()
        .zip(ys)
        .filter(|(x, y)| x.is_number() && y.is_number())
        .count();
    let desired = entry["style"]["marker"]["count"]
        .as_u64()
        .unwrap_or(120)
        .max(1) as usize;
    let selected: std::collections::HashSet<usize> =
        if desired < count && !matches!(mode, 1 | 8) && shape != "none" {
            if desired == 1 {
                [count / 2].into_iter().collect()
            } else {
                (0..desired)
                    .map(|i| {
                        ((count - 1) as f64 * i as f64 / (desired - 1) as f64).round_ties_even()
                            as usize
                    })
                    .collect()
            }
        } else {
            Default::default()
        };
    let mut ordinal = 0;
    let mut result = Vec::new();
    for (x, y) in xs.iter().zip(ys) {
        if let Some((x, y)) = x.as_f64().zip(y.as_f64()) {
            if selected.is_empty() || selected.contains(&ordinal) {
                let p = mapped(x, y, d, r);
                if clip_margin.is_none_or(|margin| {
                    p[0] >= r[0] - margin
                        && p[0] <= r[0] + r[2] + margin
                        && p[1] >= r[1] - margin
                        && p[1] <= r[1] + r[3] + margin
                }) {
                    result.extend(p);
                }
            }
            ordinal += 1;
        }
    }
    (
        if shape == "none" { "circle" } else { shape }.into(),
        result,
    )
}
pub fn pick(
    request: &Value,
    d: [f64; 4],
    r: [f64; 4],
    position: [f64; 2],
    radius: f64,
) -> Option<(usize, usize, f64, f64, f64, f64)> {
    let mut distance = radius * radius;
    let mut result = None;
    for (series, entry) in request["entries"].as_array()?.iter().enumerate() {
        for (index, (x, y)) in entry["x"]
            .as_array()?
            .iter()
            .zip(entry["y"].as_array()?)
            .enumerate()
        {
            if let Some((x, y)) = x.as_f64().zip(y.as_f64()) {
                let [px, py] = mapped(x, y, d, r);
                let next = (position[0] - px).powi(2) + (position[1] - py).powi(2);
                if next <= distance {
                    distance = next;
                    result = Some((series, index, x, y, px, py));
                }
            }
        }
    }
    result
}
