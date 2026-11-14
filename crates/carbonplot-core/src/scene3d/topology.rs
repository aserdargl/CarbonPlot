use super::*;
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
        let mut input: Input = serde_json::from_str(input).map_err(|e| e.to_string())?;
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
                points,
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
        for a in 0..3 {
            if let Some(requested) = input.limits {
                let mut p = requested[a];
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
        };
        for (series, s) in input.series.iter().enumerate() {
            let mut map = vec![None; s.points.len()];
            let mut prev = None;
            for (index, p) in s.points.iter().enumerate() {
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
                        index,
                        normal: [0.; 3],
                    });
                    map[index] = Some(id);
                    if let Some(prev) = prev {
                        if ["lines", "line_points", "points"].contains(&result.mode.as_str()) {
                            result.lines.push((prev, id));
                        }
                    }
                    prev = Some(id);
                } else {
                    prev = None;
                }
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
        Ok(result)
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
        let color = if surface {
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
    fn project(&self, p: V3, camera: &Camera, rect: [f64; 4]) -> [f64; 4] {
        let mut q = p;
        if camera.equal_scale {
            let max_span = self.limits.iter().map(|p| p[1] - p[0]).fold(0., f64::max);
            for a in 0..3 {
                q[a] *= (self.limits[a][1] - self.limits[a][0]) / max_span;
            }
        }
        let p = camera.project(q);
        let scale = rect[2].min(rect[3]) * 0.57 * camera.zoom;
        [
            rect[0] + rect[2] * (0.5 + camera.pan[0]) + p[0] * scale,
            rect[1] + rect[3] * (0.5 + camera.pan[1]) - p[1] * scale,
            p[2],
            p[3],
        ]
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
            previous.palette != style.palette
                || previous.colors != style.colors
                || previous.smooth != style.smooth
        }) {
            let mut colors = Vec::with_capacity(self.vertices.len());
            for v in &self.vertices {
                colors.push(self.gpu_vertex_color(v, &style));
            }
            self.vertex_colors = Some((style.clone(), colors));
        }
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for (v, color) in self
            .vertices
            .iter()
            .zip(&self.vertex_colors.as_ref().unwrap().1)
        {
            vertices.push(Projected {
                p: self.project(v.q, &camera, rect),
                color: *color,
            });
        }
        let project = |p| self.project(p, &camera, rect);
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
        let (sy, cy) = camera.yaw.to_radians().sin_cos();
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
            let ticks: Vec<_> = values
                .into_iter()
                .map(|v| (v, false))
                .chain(
                    minors
                        .into_iter()
                        .filter(|_| style.minor_labels)
                        .map(|v| (v, true)),
                )
                .filter(|(v, _)| *v >= self.limits[a][0] && *v <= self.limits[a][1])
                .map(|(v, minor)| {
                    let mut q = start;
                    q[a] = (v - self.limits[a][0]) / (self.limits[a][1] - self.limits[a][0]) - 0.5;
                    let raw = if self.log_axes[a] { 10_f64.powf(v) } else { v };
                    let text = self.categories[a]
                        .get(v as usize)
                        .cloned()
                        .unwrap_or_else(|| axis_tick_label(raw));
                    json!({"point":project(q),"value":raw,"text":text,"minor":minor})
                })
                .collect();
            axes.push(json!({"axis":a,"start":project(start),"end":project(end),"title":self.labels[a],"ticks":ticks}));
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
            style,
            depth: vec![],
            rgba: vec![],
            key,
        });
        Ok(())
    }
}
