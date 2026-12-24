use super::*;
pub(super) fn raster_stroke(
    target: &mut Pixmap,
    points: &[f64],
    color: [u8; 4],
    width: f64,
    scale: f32,
    dash: Option<&[f64]>,
    logical_clip: Option<Rect>,
    antialias: bool,
) -> Result<(), &'static str> {
    if !antialias {
        let mut path = PathBuilder::new();
        path.move_to(points[0] as f32, points[1] as f32);
        for point in points[2..].as_chunks::<2>().0 {
            path.line_to(point[0] as f32, point[1] as f32);
        }
        if points[..2] == points[points.len() - 2..] {
            path.close();
        }
        if let Some(path) = path.finish() {
            let mut paint = paint(color);
            paint.anti_alias = false;
            let stroke = Stroke {
                width: width as f32,
                line_cap: LineCap::Square,
                dash: dash.and_then(|values| {
                    tiny_skia::StrokeDash::new(
                        values.iter().map(|v| (v * width) as f32).collect(),
                        0.0,
                    )
                }),
                ..Stroke::default()
            };
            target.stroke_path(
                &path,
                &paint,
                &stroke,
                Transform::from_scale(scale, scale),
                None,
            );
        }
        return Ok(());
    }
    let extent = [target.width() as i32, target.height() as i32];
    let mut clip = logical_clip.map_or([0, 0, extent[0], extent[1]], |r| {
        [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * scale).round() as i32)
    });
    // Keep coverage storage local to the stroke. The rasterizer still sees
    // the full device so the dash phase and clipping lattice do not change.
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for point in points.as_chunks::<2>().0 {
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    let scale = f64::from(scale);
    let padding = width * scale + 2.0;
    for axis in 0..2 {
        clip[axis] = clip[axis].max((low[axis] * scale - padding).floor() as i32);
        clip[axis + 2] = clip[axis + 2].min((high[axis] * scale + padding).ceil() as i32);
    }
    if clip[0] >= clip[2] || clip[1] >= clip[3] {
        return Ok(());
    }
    let failure = "Could not rasterize chart stroke";
    if width * scale > 1.0 && points.len() == 4 {
        let [x0, y0, x1, y1] = [points[0], points[1], points[2], points[3]].map(|v| v * scale);
        axis_stroke(
            target,
            [x0, y0, x1, y1],
            width * scale,
            dash,
            clip,
            premultiply(color),
        );
        return Ok(());
    }
    let mut image = RasterImage::new(target.data_mut(), extent, clip).ok_or(failure)?;
    if width * scale <= 1.0 {
        let color = premultiply_with_opacity(color, (width * scale * 256.0) as u16);
        return image
            .draw_cosmetic(
                &[points],
                [scale, 0.0],
                extent,
                0,
                true,
                color,
                256,
                dash.map(|pattern| (pattern, 0.0)),
            )
            .ok_or(failure);
    }
    let stroke = RasterStroke {
        cap: RasterCap::Square,
        join: RasterJoin::Bevel,
        width,
        miter_limit: 2.0,
    };
    let outline = polyline_outline([points], stroke, false).ok_or(failure)?;
    raster_polyline(
        &mut image,
        &outline,
        extent,
        clip,
        [scale, 0.0],
        premultiply(color),
        0,
    )
    .ok_or(failure)
}

/// Wide horizontal and vertical lines use area coverage on a 16.16 grid.
/// Each dash is blended independently because square ends can touch.
pub(super) fn axis_stroke(
    target: &mut Pixmap,
    [x0, y0, x1, y1]: [f64; 4],
    width: f64,
    dash: Option<&[f64]>,
    clip: [i32; 4],
    color: [u8; 4],
) {
    let horizontal = y0 == y1;
    let (minor, mut start, end) = if horizontal {
        (y0, x0, x1)
    } else {
        (x0, y0, y1)
    };
    debug_assert!(horizontal || x0 == x1);
    if start >= end {
        return;
    }
    let mut emit = |start: f64, end: f64| {
        let half = (0.5 * (width / (end - start))) * (end - start);
        let along = [start - half, end + half];
        let across = [minor - width * 0.5, minor + width * 0.5];
        let (x, y) = if horizontal {
            (along, across)
        } else {
            (across, along)
        };
        blend_rectangle(target, x, y, clip, color);
    };
    if let Some(pattern) = dash {
        let mut remaining = end - start;
        for (index, length) in pattern.iter().cycle().enumerate() {
            let length = length * width;
            let next = if length >= remaining {
                end
            } else {
                start + length
            };
            if index % 2 == 0 && next > start {
                emit(start, next);
            }
            if next >= end || next == start {
                break;
            }
            start = next;
            remaining -= length;
        }
    } else {
        emit(start, end);
    }
}

pub(super) fn blend_rectangle(
    target: &mut Pixmap,
    x: [f64; 2],
    y: [f64; 2],
    clip: [i32; 4],
    color: [u8; 4],
) {
    let bounded = |[lo, hi]: [f64; 2], first, past| {
        let lo = lo.clamp(f64::from(first), f64::from(past));
        let hi = hi.clamp(f64::from(first), f64::from(past));
        [(lo * 65536.0) as i64, (hi * 65536.0) as i64]
    };
    let [l, r] = bounded(x, clip[0], clip[2]);
    let [t, b] = bounded(y, clip[1], clip[3]);
    if l >> 10 == r >> 10 || t >> 10 == b >> 10 {
        return;
    }
    let stride = target.width() as usize * 4;
    let pixels = target.data_mut();
    for y in (t >> 16)..((b + 65535) >> 16) {
        let coverage_y = (b.min((y + 1) << 16) - t.max(y << 16)) as u64;
        for x in (l >> 16)..((r + 65535) >> 16) {
            let coverage_x = (r.min((x + 1) << 16) - l.max(x << 16)) as u64;
            let coverage = ((coverage_x * coverage_y * 255) >> 32) as u8;
            let offset = y as usize * stride + x as usize * 4;
            blend_pixel(&mut pixels[offset..offset + 4], color, coverage);
        }
    }
}

pub(super) fn rounded_rect(x: f32, y: f32, width: f32, height: f32) -> Path {
    let radius: f32 = 4.0;
    let k = radius * 0.552_284_8;
    let right = x + width;
    let bottom = y + height;
    let mut path = PathBuilder::new();
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(
        right - radius + k,
        y,
        right,
        y + radius - k,
        right,
        y + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - radius + k,
        right - radius + k,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(x + radius, bottom);
    path.cubic_to(
        x + radius - k,
        bottom,
        x,
        bottom - radius + k,
        x,
        bottom - radius,
    );
    path.line_to(x, y + radius);
    path.cubic_to(x, y + radius - k, x + radius - k, y, x + radius, y);
    path.close();
    path.finish().expect("valid legend rectangle")
}

pub(super) fn raster_legend_frame(
    target: &mut Pixmap,
    [x, y, width, height]: [f64; 4],
    scale: f64,
    [background, border]: [[u8; 4]; 2],
) {
    let extent = [target.width() as i32, target.height() as i32];
    let [l, t, r, b] = [x, y, x + width, y + height];
    let padding = (0.5 * scale).ceil() as i32 + 1;
    let clip = [
        ((l * scale).floor() as i32 - padding).max(0),
        ((t * scale).floor() as i32 - padding).max(0),
        ((r * scale).ceil() as i32 + padding).min(extent[0]),
        ((b * scale).ceil() as i32 + padding).min(extent[1]),
    ];
    let Some(mut image) = RasterImage::new(target.data_mut(), extent, clip) else {
        return;
    };
    let outline = |padding: f64, reverse: bool| {
        let base_radius = 4.0_f64.min(width * 0.5);
        let radius = base_radius + padding;
        let [left, top, right, bottom] = [l - padding, t - padding, r + padding, b + padding];
        let [x0, x1, y0, y1] = [left + radius, right - radius, top + radius, bottom - radius];
        // Offset the corner's control polygon. A quarter-circle's two
        // control vertices travel along the 45-degree angle bisectors.
        let k = base_radius * 0.552_284_749_8 + padding * (std::f64::consts::SQRT_2 - 1.0);
        [
            (0, [left, y0]),
            (2, [left, y0 - k]),
            (3, [x0 - k, top]),
            (3, [x0, top]),
            (1, [x1, top]),
            (2, [x1 + k, top]),
            (3, [right, y0 - k]),
            (3, [right, y0]),
            (1, [right, y1]),
            (2, [right, y1 + k]),
            (3, [x1 + k, bottom]),
            (3, [x1, bottom]),
            (1, [x0, bottom]),
            (2, [x0 - k, bottom]),
            (3, [left, y1 + k]),
            (3, [left, y1]),
        ]
        .map(|(kind, [x, y])| (kind, [if reverse { l + r - x } else { x }, y]))
    };
    let _ = raster_elements(
        &mut image,
        outline(0.0, false).into_iter(),
        extent,
        clip,
        scale,
        0.0,
        premultiply(background),
    );
    if scale <= 1.0 {
        let path = outline(0.0, false);
        let mut points = vec![path[0].1];
        for segment in path[1..].as_chunks::<4>().0 {
            let start = *points.last().unwrap();
            append_cosmetic_curve(
                [start, segment[0].1, segment[1].1, segment[2].1],
                6,
                &mut points,
            );
            points.push(segment[3].1);
        }
        let last = &path[path.len() - 3..];
        let start = *points.last().unwrap();
        append_cosmetic_curve([start, last[0].1, last[1].1, last[2].1], 6, &mut points);
        points.push(path[0].1);
        let points = points.into_iter().flatten().collect::<Vec<_>>();
        let _ = image.draw_cosmetic(
            &[&points],
            [scale, 0.0],
            extent,
            0,
            false,
            premultiply_with_opacity(border, (scale * 256.0) as u16),
            256,
            None,
        );
    } else {
        let _ = raster_elements(
            &mut image,
            outline(0.5, false).into_iter().chain(outline(-0.5, true)),
            extent,
            clip,
            scale,
            0.0,
            premultiply(border),
        );
    }
}

pub(super) fn append_cosmetic_curve(
    [a, b, c, d]: [[f64; 2]; 4],
    depth: u8,
    points: &mut Vec<[f64; 2]>,
) {
    let [dx, dy] = [a[0] - d[0], a[1] - d[1]];
    let threshold = 0.25 * (dx.abs() + dy.abs());
    let deviation = |p: [f64; 2]| (dx * (d[1] - p[1]) - dy * (d[0] - p[0])).abs();
    if depth == 0 || (deviation(b) < threshold && deviation(c) < threshold) {
        points.push(d);
        return;
    }
    let middle = |p: [f64; 2], q: [f64; 2]| [0, 1].map(|i| 0.5 * (p[i] + q[i]));
    let ab = middle(a, b);
    let bc = middle(b, c);
    let cd = middle(c, d);
    let left = middle(ab, bc);
    let right = middle(bc, cd);
    let split = middle(left, right);
    append_cosmetic_curve([a, ab, left, split], depth - 1, points);
    append_cosmetic_curve([split, right, cd, d], depth - 1, points);
}
