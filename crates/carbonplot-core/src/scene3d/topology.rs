use super::*;
use rayon::prelude::*;

const PARALLEL_PROJECTION_MIN_VERTICES: usize = 65_536;

struct Projection {
    yaw: (f64, f64),
    pitch: (f64, f64),
    perspective: Option<(f64, f64)>,
    basis: Option<[V3; 3]>,
    axis_scale: Option<V3>,
    center: [f64; 2],
    scale: f64,
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0]]
}

impl Projection {
    fn new(camera: &Camera, rect: [f64; 4], limits: [[f64; 2]; 3]) -> Self {
        let axis_scale = camera.equal_scale.then(|| {
            let spans = limits.map(|[min, max]| max - min);
            let max_span = spans.into_iter().fold(0., f64::max);
            spans.map(|span| span / max_span)
        });
        let basis = camera.view_up.map(|up| {
            let (sy, cy) = camera.yaw.to_radians().sin_cos();
            let (sp, cp) = camera.pitch.to_radians().sin_cos();
            let direction = [sy * cp, cy * cp, sp];
            let mut right = cross(up, direction);
            if dot(right, right) < 1e-20 {
                right = cross([1., 0., 0.], direction);
                if dot(right, right) < 1e-20 {
                    right = cross([0., 1., 0.], direction);
                }
            }
            let right = unit(right);
            [right, cross(direction, right), direction]
        });
        Self {
            basis,
            yaw: camera.yaw.to_radians().sin_cos(),
            pitch: camera.pitch.to_radians().sin_cos(),
            perspective: (camera.projection == "perspective")
                .then(|| (camera.distance, 1. / (camera.fov.to_radians() / 2.).tan())),
            axis_scale,
            center: [
                rect[0] + rect[2] * (0.5 + camera.pan[0]),
                rect[1] + rect[3] * (0.5 + camera.pan[1]),
            ],
            scale: rect[2].min(rect[3]) * 0.57 * camera.zoom,
        }
    }

    fn project(&self, mut q: V3) -> [f64; 4] {
        if let Some(axis_scale) = self.axis_scale {
            for (coordinate, scale) in q.iter_mut().zip(axis_scale) {
                *coordinate *= scale;
            }
        }
        let (sy, cy) = self.yaw;
        let (sp, cp) = self.pitch;
        let x = cy * q[0] - sy * q[1];
        let d = sy * q[0] + cy * q[1];
        let y = cp * q[2] - sp * d;
        let depth = cp * d + sp * q[2];
        let [x, y, depth] = self.basis.map_or([x, y, depth], |basis| basis.map(|v| dot(v, q)));
        let (w, factor) = self
            .perspective
            .map_or((1., 1.), |(distance, factor)| (distance - depth, factor));
        // Keep the original f64 operation order for sampling and raster depth.
        [
            self.center[0] + (x * factor / w) * self.scale,
            self.center[1] - (y * factor / w) * self.scale,
            depth,
            1. / w,
        ]
    }
}
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:297-805
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
impl Scene3D {
    pub fn from_json(input: &str) -> Result<Self, String> {
        Self::with_executor(
            input,
            crate::executor::Executor::with_available_workers().map_err(|e| e.to_string())?,
        )
    }
    pub fn with_executor(input: &str, executor: crate::executor::Executor) -> Result<Self, String> {
        let input = serde_json::from_str(input).map_err(|e| e.to_string())?;
        Self::from_input(input, executor)
    }

    pub fn from_indexed_points(
        metadata: &str,
        xyz: &[std::sync::Arc<[crate::layout::points::IndexedXyz]>],
    ) -> Result<Self, String> {
        let mut input: Input = serde_json::from_str(metadata).map_err(|e| e.to_string())?;
        if xyz.len() != input.series.len() || !input.matrix.is_empty() {
            return Err("XYZ source count does not match scene metadata".into());
        }
        for (series, points) in input.series.iter_mut().zip(xyz) {
            if !series.points.is_empty() {
                return Err("XYZ metadata must not also contain points".into());
            }
            series.source_indices = Some(points.iter().map(|(source, _)| *source).collect());
            series.points = points.iter().map(|(_, point)| Some(*point)).collect();
        }
        let executor = crate::executor::Executor::with_available_workers().map_err(|e| e.to_string())?;
        Self::from_input(input, executor)
    }

    fn from_input(mut input: Input, executor: crate::executor::Executor) -> Result<Self, String> {
        if !["surface", "wireframe", "lines", "points", "line_points"]
            .contains(&input.mode.as_str())
        {
            return Err(String::from("Invalid 3D geometry mode"));
        }
        let mut categories = [vec![], vec![], vec![]];
        let matrix_shape = if !input.matrix.is_empty() {
            let rows = input.matrix.len();
            let cols = input.matrix[0].len();
            if rows < 2 || cols < 2 || input.matrix.iter().any(|r| r.len() != cols) {
                return Err(String::from(
                    "A surface requires a rectangular matrix of at least 2 × 2.",
                ));
            }
            let coordinates =
                |labels: &Vec<String>, n: usize| -> Result<Option<Vec<f64>>, String> {
                    let v: Vec<f64> = labels
                        .iter()
                        .map(|s| s.trim().parse::<f64>().unwrap_or(f64::NAN))
                        .collect();
                    if v.len() != n || !v.iter().all(|x| x.is_finite()) {
                        return Ok(None);
                    }
                    if !v.windows(2).all(|p| p[0] < p[1]) && !v.windows(2).all(|p| p[0] > p[1]) {
                        return Err(String::from(
                            "Numeric surface coordinates must be strictly monotonic.",
                        ));
                    }
                    Ok(Some(v))
                };
            let xs = coordinates(&input.x_labels, cols)?.unwrap_or_else(|| {
                categories[0] = input.x_labels.clone();
                (0..cols).map(|i| i as f64).collect()
            });
            let ys = coordinates(&input.y_labels, rows)?.unwrap_or_else(|| {
                categories[1] = input.y_labels.clone();
                (0..rows).map(|i| i as f64).collect()
            });
            let points = (0..rows)
                .flat_map(|r| {
                    let xs = &xs;
                    let ys = &ys;
                    let matrix = &input.matrix;
                    (0..cols).map(move |c| {
                        matrix[r][c]
                            .filter(|v| v.is_finite())
                            .map(|z| [xs[c], ys[r], z])
                    })
                })
                .collect();
            input.series = vec![Series {
                id: "matrix".into(),
                name: "Surface".into(),
                triangles: None,
                segments: None,
                points,
                source_indices: None,
            }];
            Some((rows, cols))
        } else {
            None
        };
        if input.series.is_empty() {
            return Err(String::from("No 3D series."));
        }
        let valid = |p: V3| {
            p.iter()
                .enumerate()
                .all(|(a, x)| x.is_finite() && (!input.log_axes[a] || *x > 0.))
        };
        let mut limits = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
        for p in input
            .series
            .iter()
            .flat_map(|s| s.points.iter().flatten())
            .filter(|p| valid(**p))
        {
            for a in 0..3 {
                let v = if input.log_axes[a] {
                    p[a].log10()
                } else {
                    p[a]
                };
                limits[a][0] = limits[a][0].min(v);
                limits[a][1] = limits[a][1].max(v);
            }
        }
        if limits
            .iter()
            .any(|v| !v[0].is_finite() || !v[1].is_finite())
        {
            return Err(String::from("No finite 3D samples in the selected scales."));
        }
        let mut clip_axes = [false; 2];
        for a in 0..3 {
            let matrix_limit = if matrix_shape.is_some() && a < 2 && categories[a].is_empty() {
                input.matrix_axis_limits[a]
            } else {
                None
            };
            if a < 2 {
                clip_axes[a] = matrix_limit.is_some();
            }
            if let Some(mut p) = input.limits.map(|limits| limits[a]).or(matrix_limit) {
                if !p.iter().all(|v| v.is_finite())
                    || p[0] >= p[1]
                    || input.log_axes[a] && p[0] <= 0.
                {
                    return Err(String::from("Invalid 3D axis bounds."));
                }
                if input.log_axes[a] {
                    p = p.map(f64::log10);
                }
                limits[a] = p;
            }
            if limits[a][0] == limits[a][1] {
                let d = limits[a][0].abs().max(1.) * 0.05;
                limits[a][0] -= d;
                limits[a][1] += d;
            }
            if !(limits[a][1] - limits[a][0]).is_finite() || limits[a][0] >= limits[a][1] {
                return Err(String::from("3D axis span exceeds finite precision."));
            }
        }
        let mut result = Self {
            executor,
            vertices: vec![],
            triangles: vec![],
            lines: vec![],
            limits,
            log_axes: input.log_axes,
            names: input.series.iter().map(|s| s.name.clone()).collect(),
            ids: input.series.iter().map(|s| s.id.clone()).collect(),
            labels: input.labels,
            categories,
            mode: input.mode,
            camera: input.camera.clone().unwrap_or_default(),
            home: input.camera.unwrap_or_default(),
            frame: None,
            vertex_colors: None,
            generation: 0,
            sample_count: 0,
        };
        for (series, s) in input.series.iter().enumerate() {
            let mut map = vec![None; s.points.len()];
            let mut prev: Option<(usize, usize)> = None;
            for (index, p) in s.points.iter().enumerate() {
                let source = s.source_indices.as_ref().map_or(index, |indices| indices[index]);
                if let Some(p) = p.filter(|p| valid(*p)) {
                    let q = std::array::from_fn(|a| {
                        let v = if result.log_axes[a] {
                            p[a].log10()
                        } else {
                            p[a]
                        };
                        (v - limits[a][0]) / (limits[a][1] - limits[a][0]) - 0.5
                    });
                    let id = result.vertices.len();
                    result.vertices.push(Vertex {
                        raw: p,
                        q,
                        series,
                        index: source,
                        normal: [0.; 3],
                        sample: true,
                    });
                    map[index] = Some(id);
                    if let Some((previous_source, previous_vertex)) = prev {
                        if previous_source.checked_add(1) == Some(source)
                            && s.segments.is_none()
                            && ["lines", "line_points", "points"].contains(&result.mode.as_str())
                        {
                            result.lines.push((previous_vertex, id));
                        }
                    }
                    prev = Some((source, id));
                } else {
                    prev = None;
                }
            }
            if let Some(segments) = &s.segments {
                for &[a, b] in segments {
                    let vertex = |index: usize| map.get(index).copied().flatten()
                        .ok_or_else(|| "Mesh segment references a missing or nonfinite vertex".to_owned());
                    result.lines.push((vertex(a)?, vertex(b)?));
                }
            }
            if let Some(faces) = &s.triangles {
                if !["surface", "wireframe"].contains(&result.mode.as_str()) {
                    return Err("Triangle connectivity requires a surface or wireframe".into());
                }
                let mut edges = std::collections::BTreeSet::new();
                for face in faces {
                    let vertex = |index: usize| map.get(index).copied().flatten()
                        .ok_or_else(|| "Mesh face references a missing or nonfinite vertex".to_owned());
                    let [a, b, c] = *face;
                    let triangle = [vertex(a)?, vertex(b)?, vertex(c)?];
                    result.triangles.push(triangle);
                    for (a, b) in [(triangle[0], triangle[1]), (triangle[1], triangle[2]),
                                   (triangle[2], triangle[0])] {
                        edges.insert((a.min(b), a.max(b)));
                    }
                }
                result.lines.extend(edges);
                continue;
            }
            if ["surface", "wireframe"].contains(&result.mode.as_str()) {
                let mut occupied = HashMap::new();
                let (rows, cols) = if let Some((rows, cols)) = matrix_shape {
                    for (i, id) in map.iter().enumerate() {
                        if let Some(id) = id {
                            occupied.insert((i / cols, i % cols), *id);
                        }
                    }
                    (rows, cols)
                } else {
                    let mut xs: Vec<_> = s
                        .points
                        .iter()
                        .flatten()
                        .filter(|p| valid(**p))
                        .map(|p| p[0])
                        .collect();
                    let mut ys: Vec<_> = s
                        .points
                        .iter()
                        .flatten()
                        .filter(|p| valid(**p))
                        .map(|p| p[1])
                        .collect();
                    xs.sort_by(f64::total_cmp);
                    ys.sort_by(f64::total_cmp);
                    xs.dedup();
                    ys.dedup();
                    for (i, p) in s.points.iter().enumerate() {
                        if let (Some(p), Some(id)) = (p, map[i]) {
                            let c = xs.binary_search_by(|x| x.total_cmp(&p[0])).unwrap();
                            let r = ys.binary_search_by(|y| y.total_cmp(&p[1])).unwrap();
                            if occupied.insert((r, c), id).is_some() {
                                return Err(String::from(
                                    "Surface coordinates must have unique X/Y pairs.",
                                ));
                            }
                        }
                    }
                    (ys.len(), xs.len())
                };
                // Iterate occupied cells only: scattered XYZ must never allocate X-count * Y-count.
                let mut cells: Vec<_> = occupied.iter().map(|(key, id)| (*key, *id)).collect();
                cells.sort_unstable_by_key(|(key, _)| *key);
                for ((r, c), a) in cells {
                    if c + 1 < cols {
                        if let Some(b) = occupied.get(&(r, c + 1)) {
                            result.lines.push((a, *b));
                        }
                    }
                    if r + 1 < rows {
                        if let Some(b) = occupied.get(&(r + 1, c)) {
                            result.lines.push((a, *b));
                        }
                    }
                    if r + 1 < rows && c + 1 < cols {
                        if let (Some(b), Some(c), Some(d)) = (
                            occupied.get(&(r, c + 1)),
                            occupied.get(&(r + 1, c)),
                            occupied.get(&(r + 1, c + 1)),
                        ) {
                            result.triangles.extend([[a, *b, *d], [a, *d, *c]]);
                        }
                    }
                }
            }
        }
        for face in &result.triangles {
            let n = normal(
                result.vertices[face[0]].q,
                result.vertices[face[1]].q,
                result.vertices[face[2]].q,
            );
            for id in face {
                for a in 0..3 {
                    result.vertices[*id].normal[a] += n[a];
                }
            }
        }
        for v in &mut result.vertices {
            v.normal = unit(v.normal);
        }
        result.sample_count = result.vertices.len();
        for (axis, clip) in clip_axes.into_iter().enumerate() {
            if clip {
                result.clip_matrix(axis, -0.5, true);
                result.clip_matrix(axis, 0.5, false);
            }
        }
        Ok(result)
    }

    fn clip_matrix(&mut self, axis: usize, bound: f64, keep_above: bool) {
        let inside = |v: &Vertex| {
            if keep_above { v.q[axis] >= bound } else { v.q[axis] <= bound }
        };
        let mut intersections = HashMap::new();
        let mut intersection = |vertices: &mut Vec<Vertex>, a: usize, b: usize| {
            if vertices[a].q[axis] == bound {
                return a;
            }
            if vertices[b].q[axis] == bound {
                return b;
            }
            let key = (a.min(b), a.max(b));
            *intersections.entry(key).or_insert_with(|| {
                let (a, b) = (&vertices[a], &vertices[b]);
                let t = (bound - a.q[axis]) / (b.q[axis] - a.q[axis]);
                let mut q = std::array::from_fn(|i| a.q[i] + t * (b.q[i] - a.q[i]));
                q[axis] = bound;
                let raw = std::array::from_fn(|i| {
                    let value = self.limits[i][0] + (q[i] + 0.5) * (self.limits[i][1] - self.limits[i][0]);
                    if self.log_axes[i] { 10_f64.powf(value) } else { value }
                });
                let normal = unit(std::array::from_fn(|i| a.normal[i] + t * (b.normal[i] - a.normal[i])));
                let id = vertices.len();
                vertices.push(Vertex { raw, q, series: a.series, index: 0, normal, sample: false });
                id
            })
        };
        let vertices = &mut self.vertices;
        for face in std::mem::take(&mut self.triangles) {
            let mut polygon = [0; 4];
            let mut count = 0;
            let mut a = face[2];
            for b in face {
                let (a_inside, b_inside) = (inside(&vertices[a]), inside(&vertices[b]));
                if a_inside != b_inside && vertices[a].q[axis] != bound && vertices[b].q[axis] != bound {
                    polygon[count] = intersection(vertices, a, b);
                    count += 1;
                }
                if b_inside {
                    polygon[count] = b;
                    count += 1;
                }
                a = b;
            }
            for i in 1..count.saturating_sub(1) {
                self.triangles.push([polygon[0], polygon[i], polygon[i + 1]]);
            }
        }
        self.lines.retain_mut(|(a, b)| {
            match (inside(&vertices[*a]), inside(&vertices[*b])) {
                (true, false) => *b = intersection(vertices, *a, *b),
                (false, true) => *a = intersection(vertices, *a, *b),
                (false, false) => return false,
                (true, true) => {}
            }
            a != b
        });
        for vertex in vertices {
            vertex.sample &= inside(vertex);
        }
    }
    pub(super) fn gpu_vertex_color(&self, v: &Vertex, style: &Style) -> [u8; 4] {
        let light = unit([-0.45, -0.35, 0.82]);
        let t = (v.q[2] + 0.5).clamp(0., 1.);
        let p = t * (style.palette.len() - 1) as f64;
        let i = p.floor() as usize;
        let f = p - i as f64;
        let shade = if style.smooth {
            0.32 + 0.68 * dot(v.normal, light).abs()
        } else {
            1.
        };
        let surface = self.mode == "surface" || self.mode == "wireframe";
        let color = if surface && style.solid_surfaces {
            let mut color = style.colors.get(v.series).copied().unwrap_or([37, 99, 235, 255]);
            if !style.line_series.contains(&v.series) {
                for channel in &mut color[..3] {
                    *channel = (f64::from(*channel) * shade).round() as u8;
                }
            }
            color
        } else if surface {
            let a = style.palette[i];
            let b = style.palette[(i + 1).min(style.palette.len() - 1)];
            [
                (((a[0] as f64 * (1. - f) + b[0] as f64 * f) * shade).round()) as u8,
                (((a[1] as f64 * (1. - f) + b[1] as f64 * f) * shade).round()) as u8,
                (((a[2] as f64 * (1. - f) + b[2] as f64 * f) * shade).round()) as u8,
                255,
            ]
        } else {
            *style
                .colors
                .get(v.series % style.colors.len().max(1))
                .unwrap_or(&[37, 99, 235, 255])
        };
        color
    }
    pub(super) fn project_x_boundary(&self, raw: f64, rect: [f64; 4]) -> Option<[[f64; 4]; 4]> {
        let x = if self.log_axes[0] { raw.log10() } else { raw };
        let [min, max] = self.limits[0];
        if !(min..=max).contains(&x) {
            return None;
        }
        let x = (x - min) / (max - min) - 0.5;
        let projection = Projection::new(&self.camera, rect, self.limits);
        Some([[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
            .map(|[y, z]| projection.project([x, y, z])))
    }
    pub(super) fn raw_axis_value(&self, axis: usize, value: f64) -> f64 {
        if self.log_axes[axis] {
            10_f64.powf(value)
        } else {
            value
        }
    }

    pub(super) fn axis_tick_labels(
        &self,
        axis: usize,
        coordinates: &[f64],
        style: &Style,
    ) -> AxisTickLabels {
        let values: Vec<_> = coordinates
            .iter()
            .map(|&value| self.raw_axis_value(axis, value))
            .collect();
        let mut labels: Vec<_> = coordinates
            .iter()
            .zip(&values)
            .map(|(&coordinate, &value)| {
                self.categories[axis]
                    .get(coordinate as usize)
                    .cloned()
                    .unwrap_or_else(|| axis_tick_label(value))
            })
            .collect();
        let main_format = style.main_tick_labels.as_ref();
        let mut power = main_format.map_or(0, |format| format.powers[axis].clamp(-300, 300));
        let format = |value, power| {
            main_format.map_or_else(
                || axis_tick_label(value),
                |format| crate::axes::main_tick_label(value, power, format.digits),
            )
        };
        let format_collides = || {
            main_format.is_some()
                && colliding_labels(
                    &values,
                    &values
                        .iter()
                        .map(|&value| format(value, power))
                        .collect::<Vec<_>>(),
                )
        };
        if !self.categories[axis].is_empty()
            || !(colliding_labels(&values, &labels) || format_collides())
        {
            return AxisTickLabels {
                labels,
                offset: None,
                refined_power: None,
            };
        }

        // Nearby same-sign values can be subtracted without rounding their
        // difference, keeping a compact and exact origin for the display.
        let [low, high] = self.limits[axis];
        let offset =
            (!self.log_axes[axis] && low.abs().min(high.abs()) >= high - low).then_some(low);
        let deltas: Vec<_> = values
            .iter()
            .map(|value| value - offset.unwrap_or(0.))
            .collect();
        labels = deltas.iter().map(|&value| format(value, power)).collect();
        if colliding_labels(&values, &labels) {
            let factor = 10_f64.powi(power);
            labels = deltas
                .iter()
                .map(|delta| format!("{:e}", delta / factor))
                .collect();
            if colliding_labels(&values, &labels) {
                power = 0;
                labels = deltas.iter().map(|delta| format!("{delta:e}")).collect();
            }
        }
        AxisTickLabels {
            labels,
            offset,
            refined_power: Some(power),
        }
    }

    pub(super) fn precise_colorbar_labels(&self) -> Option<Vec<String>> {
        let [low, high] = self.limits[2];
        let values: Vec<_> = (0..=4)
            .map(|i| self.raw_axis_value(2, low + i as f64 / 4. * (high - low)))
            .collect();
        let labels: Vec<_> = values.iter().map(|value| format!("{value:.2e}")).collect();
        colliding_labels(&values, &labels)
            .then(|| values.iter().map(|value| format!("{value:e}")).collect())
    }

    pub(super) fn prepare(
        &mut self,
        camera: Camera,
        width: usize,
        height: usize,
        style: Style,
        key: String,
    ) -> Result<(), String> {
        camera.validate()?;
        if style.dashes.iter().flatten().any(|pair| {
            pair.iter().any(|v| !v.is_finite() || *v <= 0.) || !(pair[0] + pair[1]).is_finite()
        }) || style
            .shapes
            .iter()
            .any(|s| !["none", "circle", "square", "triangle", "diamond"].contains(&s.as_str()))
        {
            return Err("Invalid 3D stroke or marker.".into());
        }
        if !style.pixel_ratio.is_finite() || style.pixel_ratio <= 0. || style.pixel_ratio > 8. {
            return Err("Invalid 3D pixel ratio".into());
        }
        if width < 32 || height < 32 || width > 8192 || height > 8192 || width * height > 16_777_216
        {
            return Err(
                "3D viewport must contain 32–8192 pixels per side and at most 16 million pixels."
                    .into(),
            );
        }
        if ![
            "surface",
            "surface_wire",
            "wireframe",
            "hidden_line",
            "points",
            "lines",
            "line_points",
        ]
        .contains(&style.mode.as_str())
            || style.palette.is_empty()
            || style
                .widths
                .iter()
                .chain(style.sizes.iter())
                .any(|v| !v.is_finite() || *v < 0. || *v > 100. * style.pixel_ratio)
        {
            return Err("Invalid 3D material.".into());
        }
        if self.frame.as_ref().is_some_and(|f| f.key == key) {
            return Ok(());
        }
        let ratio = style.pixel_ratio;
        let rect = style.viewport.unwrap_or([
            65. * ratio,
            38. * ratio,
            (width as f64 - 145. * ratio).max(40.),
            (height as f64 - 105. * ratio).max(40.),
        ]);
        if style.viewport.is_some()
            && (rect.iter().any(|v| !v.is_finite() || *v < 0.)
                || rect[2] < 1.
                || rect[3] < 1.
                || rect[0] + rect[2] > width as f64 + 1e-6
                || rect[1] + rect[3] > height as f64 + 1e-6)
        {
            return Err("Invalid 3D plot viewport".into());
        }
        // Vertex material is independent of camera and viewport. Keep exact
        // original color arithmetic. Grid, line width, size and pixel ratio do
        // not change vertex colors; palette, series RGBA and lighting do.
        if self.vertex_colors.as_ref().is_none_or(|(previous, _)| {
            previous.solid_surfaces != style.solid_surfaces
                || previous.line_series != style.line_series
                || previous.palette != style.palette
                || previous.colors != style.colors
                || previous.smooth != style.smooth
        }) {
            let mut colors = Vec::with_capacity(self.vertices.len());
            for v in &self.vertices {
                colors.push(self.gpu_vertex_color(v, &style));
            }
            self.vertex_colors = Some((style.clone(), colors));
        }
        let projection = Projection::new(&camera, rect, self.limits);
        let colors = &self.vertex_colors.as_ref().unwrap().1;
        let project_vertex = |(v, color): (&Vertex, &[u8; 4])| Projected {
            p: projection.project(v.q),
            color: *color,
        };
        let vertices = if self.vertices.len() >= PARALLEL_PROJECTION_MIN_VERTICES
            && self.executor.worker_count() > 1
        {
            self.executor.install(|| {
                self.vertices
                    .par_iter()
                    .zip(colors.par_iter())
                    .map(project_vertex)
                    .collect()
            })
        } else {
            self.vertices.iter().zip(colors).map(project_vertex).collect()
        };
        let project = |p| projection.project(p);
        let mut axes = Vec::new();
        let mut grid = Vec::new();
        let mut minor_grid = Vec::new();
        let plans: Vec<_> = (0..3)
            .map(|a| {
                style.grid_config.as_ref().map(|config| {
                    crate::axes::main_grid_ticks(
                        config,
                        if a == 0 { "x" } else { "y" },
                        self.limits[a][0],
                        self.limits[a][1],
                        rect[2],
                        rect[3],
                    )
                })
            })
            .collect();
        let (sy, cy) = projection.yaw;
        let front = [
            if sy >= 0. { 0.5 } else { -0.5 },
            if cy >= 0. { 0.5 } else { -0.5 },
            -0.5,
        ];
        for a in 0..3 {
            let mut start = front;
            let mut end = front;
            if a == 2 {
                // Keep the vertical scale on the silhouette rather than through the surface.
                let corner = [-0.5, 0.5]
                    .into_iter()
                    .flat_map(|x| [-0.5, 0.5].into_iter().map(move |y| [x, y, -0.5]))
                    .min_by(|p, q| project(*p)[0].total_cmp(&project(*q)[0]))
                    .unwrap();
                start = corner;
                end = corner;
            }
            start[a] = -0.5;
            end[a] = 0.5;
            let values = if let Some((major, _)) = &plans[a] {
                major.clone()
            } else if !self.categories[a].is_empty() {
                (0..self.categories[a].len())
                    .step_by(
                        (self.categories[a].len().saturating_sub(1))
                            .div_ceil(style.grid_counts[a].clamp(1, 250))
                            .max(1),
                    )
                    .map(|i| i as f64)
                    .collect()
            } else {
                crate::axes::nice_ticks_with_step(
                    self.limits[a][0],
                    self.limits[a][1],
                    style.grid_counts[a].clamp(1, 250) + 1,
                )
                .0
            };
            let minors = plans[a].as_ref().map(|p| p.1.clone()).unwrap_or_default();
            let tick_positions: Vec<_> = values
                .into_iter()
                .map(|v| (v, false))
                .chain(
                    minors
                        .into_iter()
                        .filter(|_| style.minor_labels)
                        .map(|v| (v, true)),
                )
                .filter(|(v, _)| *v >= self.limits[a][0] && *v <= self.limits[a][1])
                .collect();
            let coords: Vec<_> = tick_positions.iter().map(|&(value, _)| value).collect();
            let tick_labels = self.axis_tick_labels(a, &coords, &style);
            let ticks: Vec<_> = tick_positions
                .into_iter()
                .zip(&tick_labels.labels)
                .map(|((v, minor), text)| {
                    let mut q = start;
                    q[a] = (v - self.limits[a][0]) / (self.limits[a][1] - self.limits[a][0]) - 0.5;
                    let raw = self.raw_axis_value(a, v);
                    json!({"point":project(q),"value":raw,"text":text,"minor":minor})
                })
                .collect();
            let mut axis = json!({
                "axis":a, "start":project(start), "end":project(end),
                "title":tick_labels.title(&self.labels[a]), "ticks":ticks
            });
            if let Some(power) = tick_labels.refined_power {
                axis["refined_tick_power"] = json!(power);
            }
            axes.push(axis);
        }
        if style.grid || style.minor_grid {
            for a in 0..3 {
                for b in (a + 1)..3 {
                    let other = 3 - a - b;
                    for axis in [a, b] {
                        if let Some((major, minor)) = &plans[axis] {
                            for (values, enabled, target) in [
                                (major, style.grid, &mut grid),
                                (minor, style.minor_grid, &mut minor_grid),
                            ] {
                                if !enabled {
                                    continue;
                                }
                                for value in
                                    values.iter().step_by(values.len().div_ceil(800).max(1))
                                {
                                    let mut p = [-0.5; 3];
                                    p[other] = if other == 2 { -0.5 } else { -front[other] };
                                    p[axis] = (value - self.limits[axis][0])
                                        / (self.limits[axis][1] - self.limits[axis][0])
                                        - 0.5;
                                    let mut q = p;
                                    let across = if axis == a { b } else { a };
                                    p[across] = -0.5;
                                    q[across] = 0.5;
                                    target.push((project(p), project(q)));
                                }
                            }
                            continue;
                        }
                        let count = style.grid_counts[axis].clamp(1, 250);
                        let subdivisions = if style.minor_grid {
                            style.subdivisions[axis].min(50)
                        } else {
                            0
                        };
                        let divisions = count * (subdivisions + 1);
                        let stride = divisions.div_ceil(800).max(1);
                        for i in (0..=divisions).step_by(stride) {
                            let major = i % (subdivisions + 1) == 0;
                            if (major && !style.grid) || (!major && !style.minor_grid) {
                                continue;
                            }
                            let mut p = [-0.5; 3];
                            p[other] = if other == 2 { -0.5 } else { -front[other] };
                            p[axis] = -0.5 + i as f64 / divisions as f64;
                            let mut q = p;
                            let across = if axis == a { b } else { a };
                            p[across] = -0.5;
                            q[across] = 0.5;
                            if major {
                                grid.push((project(p), project(q)));
                            } else {
                                minor_grid.push((project(p), project(q)));
                            }
                        }
                    }
                }
            }
        }
        self.camera = camera;
        self.generation += 1;
        self.frame = Some(Frame {
            width,
            height,
            rect,
            vertices,
            grid,
            minor_grid,
            axes: json!(axes),
            colorbar_labels: if ["surface", "wireframe"].contains(&self.mode.as_str()) {
                self.precise_colorbar_labels()
            } else {
                None
            },
            style,
            depth: vec![],
            rgba: vec![],
            key,
        });
        Ok(())
    }
}

#[cfg(test)]
mod projection_tests {
    use super::*;
    use crate::executor::Executor;

    fn scalar_projection(
        mut q: V3,
        camera: &Camera,
        rect: [f64; 4],
        limits: [[f64; 2]; 3],
    ) -> [f64; 4] {
        if camera.equal_scale {
            let max_span = limits.iter().map(|p| p[1] - p[0]).fold(0., f64::max);
            for a in 0..3 {
                q[a] *= (limits[a][1] - limits[a][0]) / max_span;
            }
        }
        let (sy, cy) = camera.yaw.to_radians().sin_cos();
        let (sp, cp) = camera.pitch.to_radians().sin_cos();
        let x = cy * q[0] - sy * q[1];
        let d = sy * q[0] + cy * q[1];
        let y = cp * q[2] - sp * d;
        let depth = cp * d + sp * q[2];
        let (w, factor) = if camera.projection == "perspective" {
            (camera.distance - depth, 1. / (camera.fov.to_radians() / 2.).tan())
        } else {
            (1., 1.)
        };
        let scale = rect[2].min(rect[3]) * 0.57 * camera.zoom;
        [
            rect[0] + rect[2] * (0.5 + camera.pan[0]) + (x * factor / w) * scale,
            rect[1] + rect[3] * (0.5 + camera.pan[1]) - (y * factor / w) * scale,
            depth,
            1. / w,
        ]
    }

    #[test]
    fn full_frame_projection_matches_scalar_for_all_workers() {
        let points: Vec<_> = (0..PARALLEL_PROJECTION_MIN_VERTICES + 1)
            .map(|i| [1e9 + i as f64 / 1024., (i % 191) as f64, (i % 87) as f64 / 64.])
            .collect();
        let input = json!({"mode":"points","series":[{"points":points}]}).to_string();
        for workers in [1, 2, 4, 8] {
            let mut scene = Scene3D::with_executor(&input, Executor::new(workers).unwrap()).unwrap();
            for camera in [
                Camera::default(),
                Camera {
                    yaw: 124.3,
                    pitch: -35.2,
                    pan: [0.125, -0.25],
                    zoom: 2.75,
                    projection: "perspective".into(),
                    equal_scale: true,
                    ..Camera::default()
                },
            ] {
                let style = Style {
                    mode: "points".into(),
                    viewport: Some([53.125, 22.5, 487.25, 359.375]),
                    ..Style::default()
                };
                let key = serde_json::to_string(&camera).unwrap();
                scene.prepare(camera.clone(), 640, 480, style, key).unwrap();
                let frame = scene.frame.as_ref().unwrap();
                assert_eq!(frame.vertices.len(), points.len());
                for (vertex, projected) in scene.vertices.iter().zip(&frame.vertices) {
                    assert_eq!(
                        projected.p.map(f64::to_bits),
                        scalar_projection(vertex.q, &camera, frame.rect, scene.limits)
                            .map(f64::to_bits),
                        "worker count {workers}, source row {}",
                        vertex.index
                    );
                }
            }
        }
    }
}
