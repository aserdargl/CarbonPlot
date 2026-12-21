use super::*;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:806-1180
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
pub(super) fn weights(p: [f64; 2], a: [f64; 4], b: [f64; 4], c: [f64; 4]) -> Option<[f64; 3]> {
    let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if d.abs() < 1e-12 {
        return None;
    }
    let u = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / d;
    let v = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / d;
    let w = 1. - u - v;
    (u >= -1e-9 && v >= -1e-9 && w >= -1e-9).then_some([u, v, w])
}
pub(super) fn depth(v: &[Projected], ids: [usize; 3], w: [f64; 3]) -> f64 {
    let total = (0..3).map(|i| w[i] * v[ids[i]].p[3]).sum::<f64>();
    (0..3)
        .map(|i| w[i] * v[ids[i]].p[3] * v[ids[i]].p[2])
        .sum::<f64>()
        / total
}
/// One horizontal slice of the frame buffers. Every pixel still receives the
/// same primitives in the same order as a single full-frame pass, so banding is
/// bit-identical to the sequential rasterizer.
pub(super) struct Band<'a> {
    pub(super) width: usize,
    pub(super) height: usize,
    y0: usize,
    y1: usize,
    pub(super) depth: &'a mut [f32],
    pub(super) rgba: &'a mut [u8],
}
pub(super) struct Geo<'a> {
    pub(super) rect: [f64; 4],
    pub(super) vertices: &'a [Projected],
}
pub(super) fn put(b: &mut Band, x: i32, y: i32, z: f64, c: [u8; 4], paint: bool) {
    if x < 0 || y < 0 || x >= b.width as i32 || y >= b.height as i32 {
        return;
    }
    if (y as usize) < b.y0 || y as usize >= b.y1 {
        return;
    }
    let i = (y as usize - b.y0) * b.width + x as usize;
    if z + 1e-6 < (b.depth[i] as f64) {
        return;
    }
    b.depth[i] = z as f32;
    if paint {
        let alpha = c[3] as f64 / 255.;
        for k in 0..3 {
            b.rgba[i * 4 + k] =
                (c[k] as f64 * alpha + b.rgba[i * 4 + k] as f64 * (1. - alpha)).round() as u8;
        }
        b.rgba[i * 4 + 3] = (c[3] as f64 + b.rgba[i * 4 + 3] as f64 * (1. - alpha)).round() as u8;
    }
}
/// Inclusive pixel rows a triangle can touch (clamped to the plot rect and frame).
pub(super) fn triangle_rows(g: &Geo, height: usize, ids: [usize; 3]) -> (i32, i32) {
    let v = ids.map(|i| &g.vertices[i]);
    let miny = v
        .iter()
        .map(|v| v.p[1])
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(g.rect[1]) as i32;
    let maxy = v
        .iter()
        .map(|v| v.p[1])
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .min(g.rect[1] + g.rect[3])
        .min(height as f64 - 1.) as i32;
    (miny, maxy)
}
pub(super) fn raster_triangle(g: &Geo, b: &mut Band, ids: [usize; 3], paint: bool) {
    let v = ids.map(|i| &g.vertices[i]);
    let minx = v
        .iter()
        .map(|v| v.p[0])
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(g.rect[0]) as i32;
    let maxx = v
        .iter()
        .map(|v| v.p[0])
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .min(g.rect[0] + g.rect[2])
        .min(b.width as f64 - 1.) as i32;
    let (miny, maxy) = triangle_rows(g, b.height, ids);
    let miny = miny.max(b.y0 as i32);
    let maxy = maxy.min(b.y1 as i32 - 1);
    for y in miny..=maxy {
        for x in minx..=maxx {
            if let Some(w) = weights([x as f64 + 0.5, y as f64 + 0.5], v[0].p, v[1].p, v[2].p) {
                let z = depth(g.vertices, ids, w);
                let total = (0..3).map(|i| w[i] * v[i].p[3]).sum::<f64>();
                let mut color = [0; 4];
                for k in 0..4 {
                    color[k] = ((0..3)
                        .map(|i| w[i] * v[i].p[3] * v[i].color[k] as f64)
                        .sum::<f64>()
                        / total)
                        .round() as u8;
                }
                put(b, x, y, z, color, paint);
            }
        }
    }
}
pub(super) fn raster_line(
    g: &Geo,
    band: &mut Band,
    a: [f64; 4],
    b: [f64; 4],
    color: [u8; 4],
    width: f64,
) {
    raster_styled_line(g, band, a, b, color, width, None, &[], 0.);
}
#[allow(clippy::too_many_arguments)]
pub(super) fn raster_styled_line(
    g: &Geo,
    band: &mut Band,
    a: [f64; 4],
    b: [f64; 4],
    color: [u8; 4],
    width: f64,
    dash: Option<&[f64; 2]>,
    colors: &[[u8; 4]],
    phase: f64,
) {
    if width <= 0. {
        return;
    }
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let length = dx.hypot(dy);
    let steps = dx.abs().max(dy.abs()).ceil().min(32768.) as usize;
    let radius = ((width * 0.5).ceil() as i32).clamp(0, 128);
    for n in 0..=steps {
        let t = n as f64 / steps.max(1) as f64;
        let mut color = color;
        if let Some(dash) = dash {
            let distance = phase + t * length;
            let cycle = dash[0] + dash[1];
            if distance.rem_euclid(cycle) >= dash[0] {
                continue;
            }
            if !colors.is_empty() {
                color = colors[(distance / cycle).floor() as usize % colors.len()];
            }
        }
        let x = a[0] + dx * t;
        let y = a[1] + dy * t;
        if x < g.rect[0] - 8.
            || x > g.rect[0] + g.rect[2] + 8.
            || y < g.rect[1] - 8.
            || y > g.rect[1] + g.rect[3] + 8.
        {
            continue;
        }
        let center_y = y.round() as i32;
        if center_y + radius < band.y0 as i32 || center_y - radius >= band.y1 as i32 {
            continue;
        }
        let inv = a[3] * (1. - t) + b[3] * t;
        let z = (a[2] * a[3] * (1. - t) + b[2] * b[3] * t) / inv + 1e-5;
        for oy in -radius..=radius {
            for ox in -radius..=radius {
                if (ox * ox + oy * oy) as f64 <= (width * 0.5).max(0.55).powi(2) {
                    put(band, x.round() as i32 + ox, center_y + oy, z, color, true);
                }
            }
        }
    }
}

/// Dash phase carried from one segment to the next within a series. It depends
/// only on projected geometry, so it is computed once before banding.
pub(super) fn line_phases(
    lines: &[(usize, usize)],
    source: &[Vertex],
    projected: &[Projected],
) -> Vec<f64> {
    let mut continuity: HashMap<usize, (usize, f64)> = HashMap::new();
    lines
        .iter()
        .map(|&(a, b)| {
            let series = source[a].series;
            let phase = continuity
                .get(&series)
                .filter(|(last, _)| *last == a)
                .map(|(_, distance)| *distance)
                .unwrap_or(0.);
            let p = projected[a].p;
            let q = projected[b].p;
            continuity.insert(series, (b, phase + (p[0] - q[0]).hypot(p[1] - q[1])));
            phase
        })
        .collect()
}

/// Row ranges computed once so each band can skip primitives it cannot touch.
/// Empty vectors disable the skip (single-band path). Skipping is exact: rows
/// outside a band are rejected by `put` anyway.
pub(super) struct Prefilter {
    pub(super) triangles: Vec<(i32, i32)>,
    pub(super) lines: Vec<(i32, i32)>,
}
pub(super) fn line_rows(a: [f64; 4], b: [f64; 4], width: f64) -> (i32, i32) {
    if !(a[1].is_finite() && b[1].is_finite()) || width <= 0. {
        return (i32::MIN, i32::MAX);
    }
    let radius = ((width * 0.5).ceil() as i32).clamp(0, 128);
    (
        a[1].min(b[1]).round() as i32 - radius,
        a[1].max(b[1]).round() as i32 + radius,
    )
}

pub(super) struct RasterJob<'a> {
    pub(super) geo: Geo<'a>,
    pub(super) style: &'a Style,
    pub(super) grid: &'a [([f64; 4], [f64; 4])],
    pub(super) minor_grid: &'a [([f64; 4], [f64; 4])],
    pub(super) triangles: &'a [[usize; 3]],
    pub(super) lines: &'a [(usize, usize)],
    pub(super) source: &'a [Vertex],
    pub(super) phases: &'a [f64],
    pub(super) shapes: &'a [u8],
}
/// Frames below this many primitives rasterize on one band; fork/join would
/// cost more than it saves.
pub(super) const RASTER_PARALLEL_MIN_PRIMITIVES: usize = 20_000;

pub(super) fn render_band(job: &RasterJob, pre: &Prefilter, band: &mut Band) {
    let g = &job.geo;
    let style = job.style;
    for &(a, b) in job.grid {
        raster_line(g, band, a, b, style.grid_color, 0.6);
    }
    for &(a, b) in job.minor_grid {
        raster_line(g, band, a, b, style.subgrid_color, 0.5);
    }
    if ["surface", "surface_wire", "hidden_line"].contains(&style.mode.as_str()) {
        for (index, &face) in job.triangles.iter().enumerate() {
            if let Some(&(low, high)) = pre.triangles.get(index) {
                if high < band.y0 as i32 || low >= band.y1 as i32 {
                    continue;
                }
            }
            raster_triangle(g, band, face, style.mode != "hidden_line");
        }
    }
    if (style.mode != "surface" && style.mode != "points") || !style.line_series.is_empty() {
        for (index, &(a, b)) in job.lines.iter().enumerate() {
            if let Some(&(low, high)) = pre.lines.get(index) {
                if high < band.y0 as i32 || low >= band.y1 as i32 {
                    continue;
                }
            }
            let series = job.source[a].series;
            if style.mode == "surface" && !style.line_series.contains(&series) {
                continue;
            }
            let color = if style.mode == "surface_wire" {
                [25, 35, 55, 160]
            } else {
                g.vertices[a].color
            };
            raster_styled_line(
                g,
                band,
                g.vertices[a].p,
                g.vertices[b].p,
                color,
                *style.widths.get(series).unwrap_or(&1.2),
                style.dashes.get(series).and_then(|d| d.as_ref()),
                style
                    .pattern_colors
                    .get(series)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                job.phases[index],
            );
        }
    }
    if ["points", "line_points"].contains(&style.mode.as_str()) {
        for (i, vertex) in job.source.iter().enumerate() {
            if !vertex.sample {
                continue;
            }
            let p = g.vertices[i].p;
            let radius = (*style.sizes.get(vertex.series).unwrap_or(&7.) * 0.5)
                .clamp(0.5, (50. * style.pixel_ratio).max(0.5));
            if p[0] < g.rect[0] - radius
                || p[0] > g.rect[0] + g.rect[2] + radius
                || p[1] < g.rect[1] - radius
                || p[1] > g.rect[1] + g.rect[3] + radius
            {
                continue;
            }
            if p[1] + radius + 1. < band.y0 as f64 || p[1] - radius - 1. >= band.y1 as f64 {
                continue;
            }
            let color = g.vertices[i].color;
            let shape = job.shapes.get(vertex.series).copied().unwrap_or(0);
            if shape == 4 {
                continue;
            }
            if radius <= 0.5 {
                // A subpixel glyph still represents one visible sample.
                // Preserve depth/opacity and the explicit `none` shape.
                put(
                    band,
                    p[0].floor() as i32,
                    p[1].floor() as i32,
                    p[2] + 1e-5,
                    color,
                    true,
                );
                continue;
            }
            for y in (p[1] - radius).floor().max(g.rect[1]) as i32
                ..=(p[1] + radius).ceil().min(g.rect[1] + g.rect[3]) as i32
            {
                for x in (p[0] - radius).floor().max(g.rect[0]) as i32
                    ..=(p[0] + radius).ceil().min(g.rect[0] + g.rect[2]) as i32
                {
                    let dx = (x as f64 + 0.5 - p[0]) / radius;
                    let dy = (y as f64 + 0.5 - p[1]) / radius;
                    let inside = match shape {
                        1 => dx.abs() <= 1. && dy.abs() <= 1.,
                        2 => dx.abs() + dy.abs() <= 1.,
                        3 => dy >= -1. && dy <= 1. && dx.abs() <= (dy + 1.) / 2.,
                        _ => dx * dx + dy * dy <= 1.,
                    };
                    if inside {
                        put(band, x, y, p[2] + 1e-5, color, true);
                    }
                }
            }
        }
    }
}

/// Rasterize into fresh buffers using `bands` independent row slices.
pub(super) fn raster_into(
    job: &RasterJob,
    width: usize,
    height: usize,
    bands: usize,
    executor: &crate::executor::Executor,
) -> (Vec<u8>, Vec<f32>) {
    let mut rgba = vec![0u8; width * height * 4];
    let mut depth = vec![f32::NEG_INFINITY; width * height];
    if bands <= 1 || height < 2 || width == 0 {
        let pre = Prefilter {
            triangles: Vec::new(),
            lines: Vec::new(),
        };
        let mut band = Band {
            width,
            height,
            y0: 0,
            y1: height,
            depth: &mut depth,
            rgba: &mut rgba,
        };
        render_band(job, &pre, &mut band);
    } else {
        use rayon::prelude::*;
        let rows = height.div_ceil(bands).max(1);
        executor.install(|| {
            let g = &job.geo;
            let style = job.style;
            let pre = Prefilter {
                triangles: if ["surface", "surface_wire", "hidden_line"]
                    .contains(&style.mode.as_str())
                {
                    job.triangles
                        .par_iter()
                        .map(|&ids| triangle_rows(g, height, ids))
                        .collect()
                } else {
                    Vec::new()
                },
                lines: if (style.mode != "surface" && style.mode != "points")
                    || !style.line_series.is_empty()
                {
                    job.lines
                        .par_iter()
                        .map(|&(a, b)| {
                            let width = *style.widths.get(job.source[a].series).unwrap_or(&1.2);
                            line_rows(g.vertices[a].p, g.vertices[b].p, width)
                        })
                        .collect()
                } else {
                    Vec::new()
                },
            };
            rgba.par_chunks_mut(rows * width * 4)
                .zip(depth.par_chunks_mut(rows * width))
                .enumerate()
                .for_each(|(index, (rgba_rows, depth_rows))| {
                    let y0 = index * rows;
                    let y1 = (y0 + rows).min(height);
                    let mut band = Band {
                        width,
                        height,
                        y0,
                        y1,
                        depth: depth_rows,
                        rgba: rgba_rows,
                    };
                    render_band(job, &pre, &mut band);
                });
        });
    }
    (rgba, depth)
}

pub(super) fn shape_codes(style: &Style) -> Vec<u8> {
    // Classify once per series, without matching names for every pixel.
    style
        .shapes
        .iter()
        .map(|shape| match shape.as_str() {
            "square" => 1,
            "diamond" => 2,
            "triangle" => 3,
            "none" => 4,
            _ => 0,
        })
        .collect()
}
