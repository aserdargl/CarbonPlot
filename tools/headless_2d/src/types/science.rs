//! Vector fields, scattered fields, spectra and special coordinates.
use super::{arc, basic, linspace, same_length, Built, Curve, Plot, Style};
use crate::{
    layer::{Arrow, ColorScale, Label, Layer, Mark, Pen, Polygon, Rgba},
    FieldOptions,
};
use carbonplot_core::{
    axes::{nice_ticks_with_step, tick_labels},
    field::FieldRequest,
    science::{curve_fit, FitModel},
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

const GUIDE: Rgba = [130, 140, 155, 130];

/// Arrows with components `u` and `v`. The longest one spans `length` of the
/// X range. A ramp colors them by magnitude.
pub fn quiver(
    [x, y]: [&[f64]; 2],
    [u, v]: [&[f64]; 2],
    length: f64,
    ramp: Option<&[[u8; 3]]>,
    style: &Style,
) -> Built {
    let count = same_length(&[x, y, u, v])?;
    let speed: Vec<_> = u.iter().zip(v).map(|(u, v)| u.hypot(*v)).collect();
    let most = speed
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0., f64::max);
    let range = |c: &[f64]| crate::layer::range(c.iter().copied()).map(|[a, b]| b - a);
    let [wide, high] = [range(x), range(y)].map(|r| r.unwrap_or(0.));
    let span = if wide > 0. { wide } else { high.max(1.) };
    if most <= 0. {
        return Err("Expected at least one arrow with a length".into());
    }
    let factor = length * span / most;
    let mut lines = Vec::new();
    let mut shown = Vec::new();
    for i in 0..count {
        if speed[i].is_finite() && speed[i] > 0. {
            lines.push([[x[i], y[i]], [x[i] + u[i] * factor, y[i] + v[i] * factor]]);
            shown.push(speed[i]);
        }
    }
    let scale = ramp
        .map(|ramp| ColorScale::over(&shown, None, ramp.to_vec()))
        .transpose()?;
    let colors = scale.as_ref();
    let colors = colors.map(|scale| shown.iter().map(|v| scale.color(*v)).collect());
    let mut layer = Layer::new(vec![Mark::Segments {
        lines,
        pen: style.pen(),
        colors,
        arrow: Some(Arrow::new(7.)),
    }])
    .named(&style.name)
    .padded([0.02; 4]);
    layer.color_scale = scale;
    Ok(Plot::of(vec![layer]))
}

/// A vector field sampled on increasing axes. Rows follow Y.
pub struct VectorField<'f> {
    pub x: &'f [f64],
    pub y: &'f [f64],
    pub u: &'f [f64],
    pub v: &'f [f64],
}

impl VectorField<'_> {
    fn check(&self) -> Result<(), String> {
        let increasing = |axis: &[f64]| {
            axis.len() >= 2
                && axis.iter().all(|v| v.is_finite())
                && axis.windows(2).all(|p| p[0] < p[1])
        };
        let count = self.x.len() * self.y.len();
        if !increasing(self.x) || !increasing(self.y) {
            return Err("Expected increasing X and Y axes with at least two values".into());
        }
        if self.u.len() != count || self.v.len() != count {
            return Err("Expected one U and V value per grid point".into());
        }
        Ok(())
    }

    /// Bilinear interpolation, or `None` outside the grid or at a gap.
    fn at(&self, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
        let cell = |axis: &[f64], v: f64| {
            if !(axis[0]..=axis[axis.len() - 1]).contains(&v) {
                return None;
            }
            let i = axis.partition_point(|a| *a <= v).clamp(1, axis.len() - 1) - 1;
            Some((i, (v - axis[i]) / (axis[i + 1] - axis[i])))
        };
        let ((c, s), (r, t)) = (cell(self.x, x)?, cell(self.y, y)?);
        let width = self.x.len();
        let mix = |z: &[f64]| {
            let row = |r: usize| z[r * width + c] * (1. - s) + z[r * width + c + 1] * s;
            row(r) * (1. - t) + row(r + 1) * t
        };
        let value = [mix(self.u), mix(self.v)];
        value.iter().all(|v| v.is_finite()).then_some(value)
    }
}

/// Lines along the flow, spaced by `density` (1 is moderate).
pub fn streamlines(
    field: &VectorField<'_>,
    density: f64,
    ramp: Option<&[[u8; 3]]>,
    style: &Style,
) -> Built {
    field.check()?;
    if !(density > 0. && density <= 10.) {
        return Err("Expected a density above 0 up to 10".into());
    }
    let cells = (30. * density).ceil() as usize;
    let origin = [field.x[0], field.y[0]];
    let size = [
        field.x[field.x.len() - 1] - origin[0],
        field.y[field.y.len() - 1] - origin[1],
    ];
    let mut taken = vec![false; cells * cells];
    let cell = |p: [f64; 2]| {
        let [c, r] = [0, 1].map(|i| {
            let t = (p[i] - origin[i]) / size[i] * cells as f64;
            (t.max(0.) as usize).min(cells - 1)
        });
        r * cells + c
    };
    // Direction in units of the plot, so steps have an even length on screen.
    let direction = |p: [f64; 2], sign: f64| {
        let [u, v] = field.at(p)?;
        let speed = (u / size[0]).hypot(v / size[1]);
        (speed > 0.).then(|| [u, v].map(|c| sign * c / speed))
    };
    let step = 0.15 / cells as f64;
    let mut starts: Vec<_> = (0..cells * cells).collect();
    // Seeds from the edge inward give long lines first.
    starts.sort_by_key(|i| {
        let (r, c) = (i / cells, i % cells);
        r.min(c).min(cells - 1 - r).min(cells - 1 - c)
    });
    let mut lines = Vec::new();
    let mut speeds = Vec::new();
    let mut arrows = Vec::new();
    let mut arrow_speeds = Vec::new();
    for start in starts {
        if taken[start] {
            continue;
        }
        let seed = [start % cells, start / cells];
        let seed = [0, 1].map(|i| origin[i] + (seed[i] as f64 + 0.5) / cells as f64 * size[i]);
        let mut own = vec![start];
        let mut path = Vec::new();
        for sign in [-1., 1.] {
            let mut p = seed;
            let mut branch = Vec::new();
            for _ in 0..(6. / step) as usize {
                let Some(k1) = direction(p, sign) else { break };
                let half = [0, 1].map(|i| p[i] + k1[i] * step / 2.);
                let Some(k2) = direction(half, sign) else {
                    break;
                };
                let next = [0, 1].map(|i| p[i] + k2[i] * step);
                if field.at(next).is_none() {
                    break;
                }
                let here = cell(next);
                if own.last() != Some(&here) {
                    // Closed orbits end where they meet themselves.
                    if taken[here] || (own.len() > 4 && own[..own.len() - 3].contains(&here)) {
                        break;
                    }
                    own.push(here);
                }
                p = next;
                branch.push(p);
            }
            if sign < 0. {
                branch.reverse();
                path = branch;
                path.push(seed);
                own.reverse();
            } else {
                path.extend(branch);
            }
        }
        if own.len() < 4 {
            continue;
        }
        own.iter().for_each(|i| taken[*i] = true);
        let speed = |p: [f64; 2]| field.at(p).map_or(0., |[u, v]| u.hypot(v));
        for pair in path.chunks(3).zip(path.chunks(3).skip(1)) {
            lines.push([pair.0[0], pair.1[0]]);
            speeds.push(speed(pair.0[0]));
        }
        let middle = path.len() / 2;
        if middle >= 3 {
            arrows.push([path[middle - 3], path[middle]]);
            arrow_speeds.push(speed(path[middle]));
        }
    }
    if lines.is_empty() {
        return Err("The field has no flow to follow".into());
    }
    let scale = ramp
        .map(|ramp| ColorScale::over(&speeds, None, ramp.to_vec()))
        .transpose()?;
    let paint = |values: &[f64]| -> Option<Vec<Rgba>> {
        let scale = scale.as_ref()?;
        // Few color steps keep neighboring segments in one stroke.
        let [low, high] = scale.limits;
        let level = |v: &f64| low + ((v - low) / (high - low) * 24.).round() / 24. * (high - low);
        Some(values.iter().map(|v| scale.color(level(v))).collect())
    };
    let mut layer = Layer::new(vec![
        Mark::Segments {
            colors: paint(&speeds),
            lines,
            pen: style.pen(),
            arrow: None,
        },
        Mark::Segments {
            colors: paint(&arrow_speeds),
            lines: arrows,
            pen: Pen::new(style.color, style.width),
            arrow: Some(Arrow::new(8.)),
        },
    ])
    .named(&style.name);
    layer.color_scale = scale;
    let [x0, y0] = origin;
    Ok(Plot::of(vec![layer.bounded([
        x0,
        x0 + size[0],
        y0,
        y0 + size[1],
    ])]))
}

/// Delaunay triangles of scattered points. Repeated points are left out.
pub fn triangulate(x: &[f64], y: &[f64]) -> Result<Vec<[usize; 3]>, String> {
    same_length(&[x, y])?;
    let ranges = [x, y].map(|c| crate::layer::range(c.iter().copied()).unwrap_or([0., 1.]));
    // One scale for both axes keeps the circles round.
    let largest = ranges.iter().map(|[a, b]| b - a).fold(0., f64::max);
    if largest <= 0. {
        return Err("Expected points that do not coincide".into());
    }
    let mut points: Vec<[f64; 2]> = x
        .iter()
        .zip(y)
        .map(|(x, y)| [(x - ranges[0][0]) / largest, (y - ranges[1][0]) / largest])
        .collect();
    let mut order: Vec<_> = (0..points.len())
        .filter(|&i| points[i].iter().all(|v| v.is_finite()))
        .collect();
    order.sort_by(|&a, &b| {
        let [p, q] = [points[a], points[b]];
        p[0].total_cmp(&q[0]).then(p[1].total_cmp(&q[1]))
    });
    order.dedup_by(|a, b| points[*a] == points[*b]);
    let n = points.len();
    points.extend([[-900., -300.], [901., -300.], [0.5, 1200.]]);
    struct Circle {
        corners: [usize; 3],
        center: [f64; 2],
        squared: f64,
    }
    let circle = |corners: [usize; 3]| {
        let [a, b, c] = corners.map(|i| points[i]);
        let [bx, by, cx, cy] = [b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]];
        let d = 2. * (bx * cy - by * cx);
        if d.abs() < 1e-14 {
            return None;
        }
        let [bb, cc] = [bx * bx + by * by, cx * cx + cy * cy];
        let [ux, uy] = [(cy * bb - by * cc) / d, (bx * cc - cx * bb) / d];
        Some(Circle {
            corners,
            center: [a[0] + ux, a[1] + uy],
            squared: ux * ux + uy * uy,
        })
    };
    let mut open: Vec<Circle> = circle([n, n + 1, n + 2]).into_iter().collect();
    let mut done = Vec::new();
    for i in order {
        let p = points[i];
        let mut edges: Vec<[usize; 2]> = Vec::new();
        open.retain(|t| {
            let dx = p[0] - t.center[0];
            // Later points lie farther right, so this triangle is final.
            if dx > 0. && dx * dx > t.squared {
                done.push(t.corners);
                return false;
            }
            let dy = p[1] - t.center[1];
            if dx * dx + dy * dy >= t.squared * (1. - 1e-12) {
                return true;
            }
            let [a, b, c] = t.corners;
            edges.extend([[a, b], [b, c], [c, a]]);
            false
        });
        for (k, [a, b]) in edges.iter().enumerate() {
            let shared = edges.iter().enumerate();
            let shared = shared.filter(|(j, _)| *j != k);
            if !shared
                .map(|(_, e)| e)
                .any(|e| *e == [*b, *a] || *e == [*a, *b])
            {
                open.extend(circle([*a, *b, i]));
            }
        }
    }
    done.extend(open.iter().map(|t| t.corners));
    done.retain(|t| t.iter().all(|i| *i < n));
    if done.is_empty() {
        return Err("Expected at least three points that are not on one line".into());
    }
    fill_hull(&points, &mut done);
    Ok(done)
}

/// Add the thin triangles along the outline that the finite outer triangle of
/// [`triangulate`] leaves out.
fn fill_hull(points: &[[f64; 2]], triangles: &mut Vec<[usize; 3]>) {
    let turn = |a: usize, b: usize, c: usize| {
        let [a, b, c] = [points[a], points[b], points[c]];
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    };
    let mut outline = std::collections::BTreeMap::new();
    let mut inner = std::collections::BTreeSet::new();
    for t in triangles.iter_mut() {
        if turn(t[0], t[1], t[2]) < 0. {
            t.swap(1, 2);
        }
        let [a, b, c] = *t;
        inner.extend([[a, b], [b, c], [c, a]]);
    }
    for [a, b] in &inner {
        if !inner.contains(&[*b, *a]) {
            outline.insert(*a, *b);
        }
    }
    let mut waiting: Vec<_> = outline.keys().copied().collect();
    while let Some(a) = waiting.pop() {
        let Some(&b) = outline.get(&a) else { continue };
        let Some(&c) = outline.get(&b) else { continue };
        if c != a && turn(a, b, c) < -1e-15 {
            triangles.push([a, c, b]);
            outline.remove(&b);
            outline.insert(a, c);
            waiting.push(a);
            let before = outline.iter().find(|(_, to)| **to == a);
            waiting.extend(before.map(|(from, _)| *from));
        }
    }
}

/// The part of a polygon whose value is at least `level`, or at most with
/// `below`. Corners hold x, y and the value.
fn clip(ring: &[[f64; 3]], level: f64, below: bool) -> Vec<[f64; 3]> {
    let inside = |p: &[f64; 3]| if below { p[2] <= level } else { p[2] >= level };
    let mut output = Vec::with_capacity(ring.len() + 1);
    for (i, p) in ring.iter().enumerate() {
        let last = &ring[(i + ring.len() - 1) % ring.len()];
        if inside(p) != inside(last) {
            let t = (level - last[2]) / (p[2] - last[2]);
            output.push([0, 1, 2].map(|k| last[k] + (p[k] - last[k]) * t));
        }
        if inside(p) {
            output.push(*p);
        }
    }
    output
}

/// Filled contours of values at scattered points.
pub fn tricontour(
    [x, y, z]: [&[f64]; 3],
    triangles: Option<&[[usize; 3]]>,
    levels: usize,
    colors: &[[u8; 3]],
    mesh: bool,
) -> Built {
    let count = same_length(&[x, y, z])?;
    if !(1..=256).contains(&levels) {
        return Err("Expected 1 to 256 levels".into());
    }
    let own;
    let triangles = if let Some(triangles) = triangles {
        if triangles.iter().flatten().any(|i| *i >= count) {
            return Err("A triangle refers to a missing point".into());
        }
        triangles
    } else {
        own = triangulate(x, y)?;
        &own
    };
    let scale = ColorScale::over(z, None, colors.to_vec())?;
    let [low, high] = scale.limits;
    let edges: Vec<_> = linspace(low, high, levels + 1).collect();
    let mut bands = vec![Vec::new(); levels];
    let mut lines = Vec::new();
    for triangle in triangles {
        let ring = triangle.map(|i| [x[i], y[i], z[i]]);
        if !ring.iter().flatten().all(|v| v.is_finite()) {
            continue;
        }
        let values = ring.map(|p| p[2]);
        let [least, most] = [
            values.iter().copied().fold(f64::INFINITY, f64::min),
            values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        ];
        for (band, edge) in edges.windows(2).enumerate() {
            if most < edge[0] || least > edge[1] {
                continue;
            }
            let part = clip(&clip(&ring, edge[0], false), edge[1], true);
            if part.len() < 3 {
                continue;
            }
            if band > 0 && least < edge[0] {
                let on_edge = part
                    .iter()
                    .filter(|p| (p[2] - edge[0]).abs() <= (high - low) * 1e-12);
                let on_edge: Vec<_> = on_edge.map(|p| [p[0], p[1]]).collect();
                if let [a, b, ..] = on_edge[..] {
                    lines.push([a, b]);
                }
            }
            let color = scale.color((edge[0] + edge[1]) / 2.);
            let points = part.iter().map(|p| [p[0], p[1]]).collect();
            bands[band].push(Polygon::seamless(points, color));
        }
    }
    let mut marks: Vec<_> = bands.into_iter().map(Mark::Polygons).collect();
    marks.push(Mark::Segments {
        lines,
        pen: Pen::new([255, 255, 255, 170], 1.),
        colors: None,
        arrow: None,
    });
    if mesh {
        marks.push(wire(x, y, triangles, Pen::new([0, 0, 0, 90], 0.6)));
    }
    let mut layer = Layer::new(marks).ordered(-5);
    layer.color_scale = Some(scale);
    Ok(Plot::of(vec![layer]))
}

fn wire(x: &[f64], y: &[f64], triangles: &[[usize; 3]], pen: Pen) -> Mark<'static> {
    let mut edges: Vec<_> = triangles
        .iter()
        .flat_map(|[a, b, c]| [[*a, *b], [*b, *c], [*c, *a]])
        .map(|[a, b]| [a.min(b), a.max(b)])
        .collect();
    edges.sort_unstable();
    edges.dedup();
    let line = |pair: &[usize; 2]| pair.map(|i| [x[i], y[i]]);
    Mark::Segments {
        lines: edges.iter().map(line).collect(),
        pen,
        colors: None,
        arrow: None,
    }
}

/// Edges of a triangle mesh.
pub fn trimesh(x: &[f64], y: &[f64], triangles: Option<&[[usize; 3]]>, style: &Style) -> Built {
    let count = same_length(&[x, y])?;
    let own;
    let triangles = if let Some(triangles) = triangles {
        if triangles.iter().flatten().any(|i| *i >= count) {
            return Err("A triangle refers to a missing point".into());
        }
        triangles
    } else {
        own = triangulate(x, y)?;
        &own
    };
    let layer = Layer::new(vec![wire(x, y, triangles, style.pen())]).named(&style.name);
    Ok(Plot::of(vec![layer]))
}

/// In-place radix-2 transform. The length must be a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= n {
        let half = size / 2;
        for k in 0..half {
            let (sin, cos) = (-TAU * k as f64 / size as f64).sin_cos();
            for start in (k..n).step_by(size) {
                let other = start + half;
                let r = re[other] * cos - im[other] * sin;
                let i = re[other] * sin + im[other] * cos;
                re[other] = re[start] - r;
                im[other] = im[start] - i;
                re[start] += r;
                im[start] += i;
            }
        }
        size *= 2;
    }
}

/// Power over time and frequency in decibels, with Hann windows of `window`
/// samples (a power of two) that overlap by half.
pub fn spectrogram(signal: &[f64], rate: f64, window: usize, style: &FieldOptions) -> Built {
    if !window.is_power_of_two() || !(8..=1 << 20).contains(&window) {
        return Err("Expected a window of 8 or more samples that is a power of two".into());
    }
    if signal.len() < 2 * window || !(rate.is_finite() && rate > 0.) {
        return Err("Expected a positive sample rate and at least two windows of samples".into());
    }
    if !signal.iter().all(|v| v.is_finite()) {
        return Err("Expected a finite signal".into());
    }
    let hann: Vec<_> = (0..window)
        .map(|i| 0.5 - 0.5 * (TAU * i as f64 / window as f64).cos())
        .collect();
    let power: f64 = hann.iter().map(|w| w * w).sum::<f64>() * rate;
    let hop = window / 2;
    let frames = (signal.len() - window) / hop + 1;
    let bins = window / 2 + 1;
    let mut z = vec![0.; frames * bins];
    for frame in 0..frames {
        let part = &signal[frame * hop..][..window];
        let mean = part.iter().sum::<f64>() / window as f64;
        let mut re: Vec<_> = part
            .iter()
            .zip(&hann)
            .map(|(v, w)| (v - mean) * w)
            .collect();
        let mut im = vec![0.; window];
        fft(&mut re, &mut im);
        for bin in 0..bins {
            let twice = if bin == 0 || bin == window / 2 {
                1.
            } else {
                2.
            };
            z[bin * frames + frame] = twice * (re[bin].powi(2) + im[bin].powi(2)) / power;
        }
    }
    let top = z.iter().copied().fold(0., f64::max);
    if top <= 0. {
        return Err("The signal does not vary".into());
    }
    // 120 dB below the peak is the floor.
    z.iter_mut()
        .for_each(|v| *v = 10. * v.max(top * 1e-12).log10());
    let time: Vec<_> = (0..frames)
        .map(|i| (i * hop + window / 2) as f64 / rate)
        .collect();
    let frequency: Vec<_> = (0..bins).map(|i| i as f64 * rate / window as f64).collect();
    let field = FieldRequest {
        x: &time,
        y: &frequency,
        z: &z,
    };
    let field = field.prepare().map_err(|e| e.to_string())?;
    let mut style = style.clone();
    let peak = 10. * top.log10();
    style.limits = style.limits.or(Some([peak - 80., peak]));
    Ok(Plot {
        labels: [Some("Time (s)".into()), Some("Frequency (Hz)".into())],
        ..Plot::of(vec![Layer::field(&field, &style)?])
    })
}

/// Spectra or signals shifted by `shift` in X and Y from one to the next.
pub fn cascade(
    x: &[f64],
    curves: &[basic::Group<'_>],
    shift: [f64; 2],
    background: Rgba,
    width: f32,
) -> Built {
    let columns: Vec<_> = std::iter::once(x)
        .chain(curves.iter().map(|c| c.1))
        .collect();
    same_length(&columns)?;
    let floor = curves.iter().flat_map(|c| c.1).copied();
    let floor = crate::layer::range(floor).ok_or("Expected at least one finite value")?[0];
    let layers = curves.iter().enumerate().map(|(i, (name, values, color))| {
        let [dx, dy] = shift.map(|s| s * i as f64);
        let xs: Vec<_> = x.iter().map(|v| v + dx).collect();
        let ys: Vec<_> = values.iter().map(|v| v + dy).collect();
        let points = xs
            .iter()
            .zip(&ys)
            .filter(|(x, y)| x.is_finite() && y.is_finite());
        let mut ring: Vec<_> = points.map(|(x, y)| [*x, *y]).collect();
        if let (Some(first), Some(last)) = (ring.first().copied(), ring.last().copied()) {
            ring.push([last[0], floor + dy]);
            ring.push([first[0], floor + dy]);
        }
        Layer::new(vec![
            Mark::Polygons(vec![Polygon::filled(ring, background)]),
            Mark::Line {
                x: xs.into(),
                y: ys.into(),
                pen: Pen::new(*color, width),
            },
        ])
        .named(*name)
        // Later curves are behind.
        .ordered(-(i as i32) - 1)
        .padded([0., 0., 0.02, 0.04])
    });
    Ok(Plot::of(layers.collect()))
}

/// Fitted curve with an optional 95% confidence band of a straight line.
/// Returns the plot and a one-line summary.
pub fn fit(
    x: &[f64],
    y: &[f64],
    model: FitModel,
    log_x: bool,
    interval: bool,
    style: &Style,
) -> Result<(Plot, String), String> {
    let result = curve_fit(model, x, y, log_x).map_err(|e| e.to_string())?;
    let summary = format!("{}, R² = {:.4}", result.equation, result.r2);
    let (xs, ys): (Vec<_>, Vec<_>) = result.points.iter().map(|p| (p[0], p[1])).unzip();
    let mut layers = Vec::new();
    if interval && model == FitModel::Linear {
        let pairs = x
            .iter()
            .zip(y)
            .filter(|(x, y)| x.is_finite() && y.is_finite());
        let xs_seen: Vec<_> = pairs.map(|(x, _)| *x).collect();
        let n = xs_seen.len() as f64;
        if n > 2. {
            let mean = xs_seen.iter().sum::<f64>() / n;
            let spread: f64 = xs_seen.iter().map(|x| (x - mean).powi(2)).sum();
            let error = result.rmse * (n / (n - 2.)).sqrt();
            let t = student_t(n - 2.);
            let half = |x: f64| t * error * (1. / n + (x - mean).powi(2) / spread).sqrt();
            let low: Vec<_> = xs.iter().zip(&ys).map(|(x, y)| y - half(*x)).collect();
            let high: Vec<_> = xs.iter().zip(&ys).map(|(x, y)| y + half(*x)).collect();
            let shade = Style {
                name: String::new(),
                fill_alpha: 0.18,
                ..style.clone()
            };
            layers.extend(basic::band(&xs, &low, &high, &shade, false)?.layers);
        }
    }
    layers.extend(basic::line(xs, ys, style, false)?.layers);
    Ok((Plot::of(layers), summary))
}

/// Two-sided 95% quantile of Student's t distribution.
pub fn student_t(freedom: f64) -> f64 {
    // The density is integrated numerically and the quantile found by bisection.
    let area = |t: f64| {
        let steps = 400;
        let h = t / f64::from(steps);
        let f = |x: f64| (1. + x * x / freedom).powf(-(freedom + 1.) / 2.);
        let inner = (1..steps).map(|i| f(h * f64::from(i)) * if i % 2 == 0 { 2. } else { 4. });
        (f(0.) + f(t) + inner.sum::<f64>()) * h / 3.
    };
    // Normalizing constant from the gamma function ratio by recurrence.
    let (mut ratio, mut k) = if (freedom % 2.) == 1. {
        (1. / PI, 1.)
    } else {
        (0.5 / 2.0_f64.sqrt(), 2.)
    };
    let exact = freedom < 300.;
    while exact && k < freedom {
        // c(k + 2) / c(k) with c(k) = Γ((k+1)/2) / (√(kπ) Γ(k/2)).
        ratio *= (k + 1.) / k * (k / (k + 2.)).sqrt();
        k += 2.;
    }
    if !exact {
        ratio = 1. / TAU.sqrt();
    }
    let (mut low, mut high) = (1.5, 13.);
    for _ in 0..50 {
        let middle = (low + high) / 2.;
        if area(middle) * ratio < 0.475 {
            low = middle;
        } else {
            high = middle;
        }
    }
    high
}

/// Text style shared by round axes.
fn guide_label(text: String, at: [f64; 2]) -> Mark<'static> {
    Mark::Text(Label::new(text, at).sized(8.))
}

/// Radius ticks from 0 to at least `most`.
fn radii(most: f64) -> Vec<f64> {
    let ticks = nice_ticks_with_step(0., most, 5).0;
    let mut ticks: Vec<_> = ticks.into_iter().filter(|t| *t > 0.).collect();
    let step = ticks.first().copied().unwrap_or(1.);
    while ticks.last().is_none_or(|t| *t < most * (1. - 1e-9)) {
        ticks.push(ticks.last().map_or(step, |t| t + step));
    }
    ticks
}

/// Circles and spokes of polar axes. Angles run counterclockwise from the
/// right, or clockwise from the top as on a compass.
pub fn polar_axes(most: f64, compass: bool) -> (Layer<'static>, f64) {
    let ticks = radii(most);
    let limit = ticks[ticks.len() - 1];
    let ring = |r: f64| arc([0.; 2], r, 0., TAU).collect::<Vec<_>>();
    let outline = |r: f64, pen: Pen| Polygon {
        rings: vec![ring(r)],
        fill: None,
        outline: Some(pen),
    };
    let guides = ticks[..ticks.len() - 1].iter();
    let mut circles: Vec<_> = guides.map(|r| outline(*r, Pen::new(GUIDE, 0.8))).collect();
    circles.push(outline(limit, Pen::new([70, 80, 95, 255], 1.2)));
    let spokes = (0..12).map(|i| {
        let (sin, cos) = (f64::from(i) * PI / 6.).sin_cos();
        [[0., 0.], [limit * cos, limit * sin]]
    });
    let mut marks = vec![
        Mark::Polygons(circles),
        Mark::Segments {
            lines: spokes.collect(),
            pen: Pen::new(GUIDE, 0.8),
            colors: None,
            arrow: None,
        },
    ];
    if compass {
        for (i, name) in ["N", "NE", "E", "SE", "S", "SW", "W", "NW"]
            .into_iter()
            .enumerate()
        {
            let angle = FRAC_PI_2 - i as f64 * PI / 4.;
            let at = [angle.cos(), angle.sin()].map(|v| v * limit * 1.09);
            marks.push(guide_label(name.into(), at));
        }
    } else {
        for i in 0..12 {
            let angle = f64::from(i) * PI / 6.;
            let at = [angle.cos(), angle.sin()].map(|v| v * limit * 1.11);
            marks.push(guide_label(format!("{}°", i * 30), at));
        }
    }
    let direction = PI * if compass { 0.44 } else { 0.125 };
    for (r, text) in ticks.iter().zip(tick_labels(&ticks)) {
        let at = [direction.cos() * r, direction.sin() * r];
        let label = Label::new(text, at).sized(7.);
        marks.push(Mark::Text(label.shifted([2., -6.])));
    }
    let edge = limit * 1.2;
    let layer = Layer::new(marks).ordered(-20);
    (layer.bounded([-edge, edge, -edge, edge]), limit)
}

/// Curves over angles in radians and radii.
pub fn polar(curves: &[Curve<'_, 2>], limit: Option<f64>) -> Built {
    let mut most = 0.0_f64;
    for curve in curves {
        same_length(&curve.data)?;
        let r = curve.data[1].iter().copied().filter(|r| r.is_finite());
        if r.clone().any(|r| r < 0.) {
            return Err("Expected radii of zero or more".into());
        }
        most = r.fold(most, f64::max);
    }
    let most = limit.unwrap_or(most);
    if !(most.is_finite() && most > 0.) {
        return Err("Expected at least one positive radius".into());
    }
    let mut layers = vec![polar_axes(most, false).0];
    for curve in curves {
        let [theta, r] = curve.data;
        let points = theta.iter().zip(r).map(|(t, r)| (r * t.cos(), r * t.sin()));
        let (x, y) = points.unzip();
        layers.push(curve.layer(x, y));
    }
    Ok(Plot::bare(layers))
}

/// Shares of three parts as points in a triangle. The first part is 100% at
/// the lower left corner, the second at the lower right and the third on top.
pub fn ternary(curves: &[Curve<'_, 3>], names: [&str; 3]) -> Built {
    let height = 3.0_f64.sqrt() / 2.;
    let place = |b: f64, c: f64| [b + c / 2., c * height];
    let mut guides = Vec::new();
    let mut marks = Vec::new();
    for i in 1..5 {
        let t = f64::from(i) / 5.;
        guides.push([place(0., t), place(1. - t, t)]);
        guides.push([place(t, 0.), place(t, 1. - t)]);
        guides.push([place(1. - t, 0.), place(0., 1. - t)]);
        let text = |v: f64| format!("{:.0}", v * 100.);
        let label = |text: String, at: [f64; 2], shift: [f64; 2]| {
            Mark::Text(Label::new(text, at).sized(7.5).shifted(shift))
        };
        marks.push(label(text(1. - t), place(t, 0.), [-4., 11.]));
        marks.push(label(text(t), place(t, 1. - t), [14., -4.]));
        marks.push(label(text(1. - t), place(0., 1. - t), [-13., -4.]));
    }
    let corners = vec![place(0., 0.), place(1., 0.), place(0., 1.)];
    let frame = Polygon {
        rings: vec![corners],
        fill: None,
        outline: Some(Pen::new([70, 80, 95, 255], 1.3)),
    };
    marks.push(Mark::Segments {
        lines: guides,
        pen: Pen::new(GUIDE, 0.8),
        colors: None,
        arrow: None,
    });
    marks.push(Mark::Polygons(vec![frame]));
    for (name, (at, shift)) in names.into_iter().zip([
        (place(0., 0.), [-6., 30.]),
        (place(1., 0.), [6., 30.]),
        (place(0., 1.), [0., -14.]),
    ]) {
        marks.push(Mark::Text(Label::new(name, at).sized(10.).shifted(shift)));
    }
    let axes = Layer::new(marks).ordered(-20);
    let mut layers = vec![axes.bounded([-0.12, 1.12, -0.14, height + 0.1])];
    for curve in curves {
        let [a, b, c] = curve.data;
        let count = same_length(&curve.data)?;
        let (mut x, mut y) = (Vec::new(), Vec::new());
        for i in 0..count {
            let sum = a[i] + b[i] + c[i];
            if sum > 0. && a[i].min(b[i]).min(c[i]) >= 0. {
                let [px, py] = place(b[i] / sum, c[i] / sum);
                x.push(px);
                y.push(py);
            }
        }
        if x.is_empty() {
            return Err("Expected shares of zero or more with a positive sum".into());
        }
        layers.push(curve.layer(x, y));
    }
    Ok(Plot::bare(layers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangles_cover_a_grid_and_random_points() {
        let points: Vec<_> = (0..49)
            .map(|i| [f64::from(i % 7), f64::from(i / 7)])
            .collect();
        let x: Vec<_> = points.iter().map(|p| p[0]).collect();
        let y: Vec<_> = points.iter().map(|p| p[1]).collect();
        let area = |x: &[f64], y: &[f64], triangles: &[[usize; 3]]| -> f64 {
            let one = |[a, b, c]: &[usize; 3]| {
                ((x[*b] - x[*a]) * (y[*c] - y[*a]) - (y[*b] - y[*a]) * (x[*c] - x[*a])).abs() / 2.
            };
            triangles.iter().map(one).sum()
        };
        let triangles = triangulate(&x, &y).unwrap();
        assert!((area(&x, &y, &triangles) - 36.).abs() < 1e-9);
        let mut noise = super::super::Noise(3);
        let mut x: Vec<_> = (0..400).map(|_| noise.next()).collect();
        let mut y: Vec<_> = (0..400).map(|_| noise.next()).collect();
        x.extend([0., 1., 1., 0., 0.]);
        y.extend([0., 0., 1., 1., 0.]);
        let triangles = triangulate(&x, &y).unwrap();
        assert!((area(&x, &y, &triangles) - 1.).abs() < 1e-9);
        assert!(triangulate(&[0., 1., 2.], &[0., 1., 2.]).is_err());
    }

    #[test]
    fn t_quantiles_match_tables() {
        for (freedom, expected) in [
            (1., 12.706),
            (2., 4.303),
            (10., 2.228),
            (30., 2.042),
            (1000., 1.962),
        ] {
            assert!((student_t(freedom) - expected).abs() < 0.003, "{freedom}");
        }
    }

    #[test]
    fn spectrogram_peaks_at_the_signal_frequency() {
        let mut re: Vec<_> = (0..64)
            .map(|i| (TAU * 5. * f64::from(i) / 64.).cos())
            .collect();
        let mut im = vec![0.; 64];
        fft(&mut re, &mut im);
        assert!((re[5] - 32.).abs() < 1e-9 && re[6].abs() < 1e-9 && im[5].abs() < 1e-9);
        let signal: Vec<_> = (0..4096)
            .map(|i| (TAU * 100. * f64::from(i) / 1000.).sin())
            .collect();
        assert!(spectrogram(&signal, 1000., 256, &FieldOptions::default()).is_ok());
        assert!(spectrogram(&signal, 1000., 100, &FieldOptions::default()).is_err());
    }
}
