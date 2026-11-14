use super::*;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:1181-1448
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96

impl Scene3D {
    pub fn new(input_json: &str) -> Result<Self, String> {
        Self::from_json(input_json)
    }
    pub fn camera_json(&self) -> String {
        serde_json::to_string(&self.camera).unwrap()
    }

    pub fn depth_ready(&self) -> bool {
        self.frame.as_ref().is_some_and(|f| !f.depth.is_empty())
    }
    pub fn ensure_frame(
        &mut self,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
    ) -> Result<(), String> {
        let camera: Camera = serde_json::from_str(camera_json).map_err(|e| e.to_string())?;
        let style: Style = serde_json::from_str(style_json).map_err(|e| e.to_string())?;
        let key = format!("{camera_json}:{width}:{height}:{style_json}");
        self.prepare(camera, width, height, style, key)
    }
    pub fn labels_json(&mut self, labels_json: &str) -> Result<(), String> {
        let labels: [String; 3] = serde_json::from_str(labels_json).map_err(|e| e.to_string())?;
        if labels != self.labels {
            self.labels = labels;
            self.frame = None;
        }
        Ok(())
    }
    /// Update interactive GPU camera without allocating a projected CPU frame.
    pub fn gpu_camera_json(&mut self, camera_json: &str) -> Result<(), String> {
        let camera: Camera = serde_json::from_str(camera_json).map_err(|e| e.to_string())?;
        camera.validate()?;
        self.camera = camera;
        Ok(())
    }
    pub fn navigate_json(&mut self, action: &str, dx: f64, dy: f64) -> Result<String, String> {
        if !dx.is_finite() || !dy.is_finite() {
            return Err(String::from("Invalid 3D navigation delta"));
        }
        let mut c = self.camera.clone();
        match action {
            "orbit" => {
                c.yaw = (c.yaw + dx * 0.45 + 180.).rem_euclid(360.) - 180.;
                c.pitch = (c.pitch + dy * 0.45).clamp(-89.9, 89.9);
            }
            "pan" => {
                c.pan[0] = (c.pan[0] + dx).clamp(-20., 20.);
                c.pan[1] = (c.pan[1] + dy).clamp(-20., 20.);
            }
            "zoom" => c.zoom = (c.zoom * (dx * 0.15).exp()).clamp(0.05, 40.),
            "fit" => {
                c.zoom = 1.;
                c.pan = [0., 0.];
            }
            "home" => c = self.home.clone(),
            "front" => {
                c.yaw = 0.;
                c.pitch = 0.;
            }
            "back" => {
                c.yaw = 180.;
                c.pitch = 0.;
            }
            "top" => {
                c.yaw = 0.;
                c.pitch = 90.;
            }
            "right" => {
                c.yaw = 90.;
                c.pitch = 0.;
            }
            "isometric" => {
                c.yaw = -45.;
                c.pitch = 35.26438968;
            }
            _ => return Err(String::from("Unknown 3D navigation command")),
        }
        c.validate()?;
        self.camera = c;
        Ok(self.camera_json())
    }

    pub fn frame_json(
        &mut self,
        camera_json: &str,
        width: usize,
        height: usize,
        style_json: &str,
        vector: bool,
    ) -> Result<String, String> {
        let camera: Camera = serde_json::from_str(camera_json).map_err(|e| e.to_string())?;
        let style: Style = serde_json::from_str(style_json).map_err(|e| e.to_string())?;
        let key = format!("{camera_json}:{width}:{height}:{style_json}");
        self.prepare(camera, width, height, style, key)?;
        let f = self.frame.as_ref().unwrap();
        let mut triangles = Vec::new();
        if vector {
            let mut order: Vec<_> = (0..self.triangles.len()).collect();
            order.sort_by(|a, b| {
                let z = |i: usize| {
                    self.triangles[i]
                        .iter()
                        .map(|v| f.vertices[*v].p[2])
                        .sum::<f64>()
                };
                z(*a).total_cmp(&z(*b))
            });
            for i in order {
                let t = self.triangles[i];
                triangles.push(json!({"points":t.map(|i|f.vertices[i].p),"colors":t.map(|i|f.vertices[i].color)}));
            }
        }
        let samples: Vec<_> = self
            .vertices
            .iter()
            .zip(&f.vertices)
            .take(if vector { usize::MAX } else { 4096 })
            .map(|(v, p)| json!({"point":p.p,"xyz":v.raw,"series":v.series,"source_index":v.index}))
            .collect();
        let lines: Vec<_> = if vector {
            self.lines.iter().map(|(a,b)|json!({"points":[f.vertices[*a].p,f.vertices[*b].p],"color":f.vertices[*a].color,"series":self.vertices[*a].series})).collect()
        } else {
            vec![]
        };
        Ok(json!({"rect":f.rect,"axes":f.axes,"grid":f.grid,"samples":samples,"triangles":triangles,"lines":lines,"limits":self.limits,"log_axes":self.log_axes,"point_count":self.vertices.len(),"triangle_count":self.triangles.len(),"generation":self.generation,"series_names":self.names,"mode":self.mode}).to_string())
    }
    pub fn raster_frame(&mut self) -> Result<Vec<u8>, String> {
        let f = self
            .frame
            .as_mut()
            .ok_or_else(|| String::from("Prepare a 3D frame first"))?;
        if f.rgba.is_empty() {
            let source = &self.vertices;
            let triangles = &self.triangles;
            let lines = &self.lines;
            {
                let phases = if f.style.mode != "surface" && f.style.mode != "points" {
                    line_phases(lines, source, &f.vertices)
                } else {
                    Vec::new()
                };
                let shapes = shape_codes(&f.style);
                let primitives = triangles.len()
                    + lines.len()
                    + source.len()
                    + f.grid.len()
                    + f.minor_grid.len();
                let bands = if primitives < RASTER_PARALLEL_MIN_PRIMITIVES || f.height < 64 {
                    1
                } else {
                    self.executor.worker_count() * 2
                };
                let (rgba, depth) = {
                    let job = RasterJob {
                        geo: Geo {
                            rect: f.rect,
                            vertices: &f.vertices,
                        },
                        style: &f.style,
                        grid: &f.grid,
                        minor_grid: &f.minor_grid,
                        triangles,
                        lines,
                        source,
                        phases: &phases,
                        shapes: &shapes,
                    };
                    raster_into(&job, f.width, f.height, bands, &self.executor)
                };
                f.rgba = rgba;
                f.depth = depth;
            }
        }
        Ok(f.rgba.clone())
    }
    pub fn pick_json(&self, x: f64, y: f64, radius: f64) -> Result<String, String> {
        let f = self
            .frame
            .as_ref()
            .ok_or_else(|| String::from("Prepare a 3D frame first"))?;
        if ![x, y, radius].iter().all(|v| v.is_finite()) || radius < 0. {
            return Err(String::from("Invalid 3D pick"));
        }
        if x < f.rect[0] || y < f.rect[1] || x > f.rect[0] + f.rect[2] || y > f.rect[1] + f.rect[3]
        {
            return Ok("null".into());
        }
        let mut surface = None;
        let mut closest = f64::NEG_INFINITY;
        if ["surface", "surface_wire", "hidden_line"].contains(&f.style.mode.as_str()) {
            for t in &self.triangles {
                if let Some(w) = weights(
                    [x, y],
                    f.vertices[t[0]].p,
                    f.vertices[t[1]].p,
                    f.vertices[t[2]].p,
                ) {
                    let z = depth(&f.vertices, *t, w);
                    if z > closest {
                        closest = z;
                        surface = Some((*t, w));
                    }
                }
            }
        }
        let mut best = None;
        let mut dist = radius * radius;
        let mut best_depth = f64::NEG_INFINITY;
        for (i, p) in f.vertices.iter().enumerate() {
            let d = (p.p[0] - x).powi(2) + (p.p[1] - y).powi(2);
            let visible = if !f.depth.is_empty() {
                let px = p.p[0].round() as i32;
                let py = p.p[1].round() as i32;
                px >= 0
                    && py >= 0
                    && px < f.width as i32
                    && py < f.height as i32
                    && p.p[2] + 0.002 >= f.depth[py as usize * f.width + px as usize] as f64
            } else {
                true
            };
            if visible && d <= dist + 1e-9 && (d < dist - 1e-9 || p.p[2] > best_depth) {
                best = Some(i);
                dist = d;
                best_depth = p.p[2];
            }
        }
        if let Some(i) = best {
            let v = &self.vertices[i];
            return Ok(json!({"kind":"point","xyz":v.raw,"series":v.series,"series_id":self.ids[v.series],"source_index":v.index,"point":f.vertices[i].p,"interpolated":false}).to_string());
        }
        if let Some((t, w)) = surface {
            let total = (0..3).map(|i| w[i] * f.vertices[t[i]].p[3]).sum::<f64>();
            let xyz: V3 = std::array::from_fn(|a| {
                (0..3)
                    .map(|i| {
                        let raw = self.vertices[t[i]].raw[a];
                        w[i] * f.vertices[t[i]].p[3]
                            * if self.log_axes[a] { raw.log10() } else { raw }
                    })
                    .sum::<f64>()
                    / total
            });
            let xyz: V3 = std::array::from_fn(|a| {
                if self.log_axes[a] {
                    10_f64.powf(xyz[a])
                } else {
                    xyz[a]
                }
            });
            return Ok(json!({"kind":"surface","xyz":xyz,"series":self.vertices[t[0]].series,"source_indices":t.map(|i|self.vertices[i].index),"point":[x,y,closest,1.],"interpolated":true}).to_string());
        }
        Ok("null".into())
    }
    pub fn statistics_json(&self) -> String {
        json!({"points":self.vertices.len(),"triangles":self.triangles.len(),"segments":self.lines.len(),"frame_generation":self.generation,"limits":self.limits}).to_string()
    }
}
