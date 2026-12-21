use super::*;
impl Scene3D {
    pub(in crate::scene3d) fn gpu_vertex_color(&self, v: &Vertex, style: &Style) -> [u8; 4] {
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
            let mut color = style
                .colors
                .get(v.series)
                .copied()
                .unwrap_or([37, 99, 235, 255]);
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
    pub(in crate::scene3d) fn project_x_boundary(
        &self,
        raw: f64,
        rect: [f64; 4],
    ) -> Option<[[f64; 4]; 4]> {
        let x = if self.log_axes[0] { raw.log10() } else { raw };
        let [min, max] = self.limits[0];
        if !(min..=max).contains(&x) {
            return None;
        }
        let x = (x - min) / (max - min) - 0.5;
        let projection = Projection::new(&self.camera, rect, self.limits);
        Some(
            [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
                .map(|[y, z]| projection.project([x, y, z])),
        )
    }
    pub(in crate::scene3d) fn raw_axis_value(&self, axis: usize, value: f64) -> f64 {
        if self.log_axes[axis] {
            10_f64.powf(value)
        } else {
            value
        }
    }

    pub(in crate::scene3d) fn axis_tick_labels(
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

    pub(in crate::scene3d) fn precise_colorbar_labels(&self) -> Option<Vec<String>> {
        let [low, high] = self.limits[2];
        let values: Vec<_> = (0..=4)
            .map(|i| self.raw_axis_value(2, low + i as f64 / 4. * (high - low)))
            .collect();
        let labels: Vec<_> = values.iter().map(|value| format!("{value:.2e}")).collect();
        colliding_labels(&values, &labels)
            .then(|| values.iter().map(|value| format!("{value:e}")).collect())
    }

    pub(in crate::scene3d) fn prepare(
        &mut self,
        camera: Camera,
        width: usize,
        height: usize,
        style: Style,
        key: String,
    ) -> Result<(), String> {
        camera.validate().map_err(|e| e.to_string())?;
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
            self.vertices
                .iter()
                .zip(colors)
                .map(project_vertex)
                .collect()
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
