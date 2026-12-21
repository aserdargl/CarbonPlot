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
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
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
        let [x, y, depth] = self
            .basis
            .map_or([x, y, depth], |basis| basis.map(|v| dot(v, q)));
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
    pub fn from_json(input: &str) -> crate::Result<Self> {
        let executor = crate::executor::Executor::with_available_workers()?;
        Self::with_executor(input, executor)
    }
    pub fn with_executor(input: &str, executor: crate::executor::Executor) -> crate::Result<Self> {
        let input = serde_json::from_str(input).map_err(|e| Error::Scene3D(e.to_string()))?;
        Self::from_input(input, executor).map_err(Error::Scene3D)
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
        let executor =
            crate::executor::Executor::with_available_workers().map_err(|e| e.to_string())?;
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
                let source = s
                    .source_indices
                    .as_ref()
                    .map_or(index, |indices| indices[index]);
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
                    let vertex = |index: usize| {
                        map.get(index).copied().flatten().ok_or_else(|| {
                            "Mesh segment references a missing or nonfinite vertex".to_owned()
                        })
                    };
                    result.lines.push((vertex(a)?, vertex(b)?));
                }
            }
            if let Some(faces) = &s.triangles {
                if !["surface", "wireframe"].contains(&result.mode.as_str()) {
                    return Err("Triangle connectivity requires a surface or wireframe".into());
                }
                let mut edges = std::collections::BTreeSet::new();
                for face in faces {
                    let vertex = |index: usize| {
                        map.get(index).copied().flatten().ok_or_else(|| {
                            "Mesh face references a missing or nonfinite vertex".to_owned()
                        })
                    };
                    let [a, b, c] = *face;
                    let triangle = [vertex(a)?, vertex(b)?, vertex(c)?];
                    result.triangles.push(triangle);
                    for (a, b) in [
                        (triangle[0], triangle[1]),
                        (triangle[1], triangle[2]),
                        (triangle[2], triangle[0]),
                    ] {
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
            if keep_above {
                v.q[axis] >= bound
            } else {
                v.q[axis] <= bound
            }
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
                    let value =
                        self.limits[i][0] + (q[i] + 0.5) * (self.limits[i][1] - self.limits[i][0]);
                    if self.log_axes[i] {
                        10_f64.powf(value)
                    } else {
                        value
                    }
                });
                let normal = unit(std::array::from_fn(|i| {
                    a.normal[i] + t * (b.normal[i] - a.normal[i])
                }));
                let id = vertices.len();
                vertices.push(Vertex {
                    raw,
                    q,
                    series: a.series,
                    index: 0,
                    normal,
                    sample: false,
                });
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
                if a_inside != b_inside
                    && vertices[a].q[axis] != bound
                    && vertices[b].q[axis] != bound
                {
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
                self.triangles
                    .push([polygon[0], polygon[i], polygon[i + 1]]);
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
}
mod projection;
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
            (
                camera.distance - depth,
                1. / (camera.fov.to_radians() / 2.).tan(),
            )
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
            .map(|i| {
                [
                    1e9 + i as f64 / 1024.,
                    (i % 191) as f64,
                    (i % 87) as f64 / 64.,
                ]
            })
            .collect();
        let input = json!({"mode":"points","series":[{"points":points}]}).to_string();
        for workers in [1, 2, 4, 8] {
            let mut scene =
                Scene3D::with_executor(&input, Executor::new(workers).unwrap()).unwrap();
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
