// Preserve original expressions/control flow; ok_expect is in the source parity test.
#![allow(
    clippy::collapsible_if,
    clippy::manual_range_contains,
    clippy::needless_range_loop,
    clippy::field_reassign_with_default,
    clippy::ok_expect
)]
#![allow(dead_code)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:6-296
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

type V3 = [f64; 3];

/// One physical raster budget for screen DPI, vector embedding and interaction.
pub(crate) fn raster_plan(
    width: f64,
    height: f64,
    dpr: f64,
    export_scale: f64,
    antialias: bool,
    interacting: bool,
) -> Result<(usize, usize, f64), String> {
    if [width, height, dpr, export_scale]
        .iter()
        .any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err("Invalid 3D raster dimensions or scale".into());
    }
    let requested =
        (dpr.max(1.) * export_scale.max(1.) * if antialias && !interacting { 2. } else { 1. })
            .min(8.);
    let ratio = requested
        .min(8192. / width)
        .min(8192. / height)
        .min((16_777_216. / width / height).sqrt());
    let (w, h) = (
        (width * ratio).floor() as usize,
        (height * ratio).floor() as usize,
    );
    if !ratio.is_finite() || ratio <= 0. || w < 32 || h < 32 {
        return Err("3D raster aspect ratio cannot fit the viewport budget".into());
    }
    Ok((w, h, ratio))
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ViewState {
    camera: Camera,
    material: Option<String>,
    lighting: bool,
}
pub(crate) fn validate_view(value: Value) -> Result<Value, String> {
    let state: ViewState = serde_json::from_value(value).map_err(|e| e.to_string())?;
    state.camera.validate()?;
    if state.material.as_ref().is_some_and(|v| {
        ![
            "surface",
            "surface_wire",
            "wireframe",
            "hidden_line",
            "points",
            "lines",
            "line_points",
        ]
        .contains(&v.as_str())
    }) {
        return Err("Invalid 3D render mode".into());
    }
    serde_json::to_value(state).map_err(|e| e.to_string())
}
fn axis_tick_label(raw: f64) -> String {
    if raw != 0. && (raw.abs() >= 1e5 || raw.abs() < 1e-3) {
        format!("{raw:.2e}")
    } else {
        format!("{raw:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}
fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V3, b: V3) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}
fn normal(a: V3, b: V3, c: V3) -> V3 {
    let u = sub(b, a);
    let v = sub(c, a);
    unit([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ])
}
fn unit(v: V3) -> V3 {
    let d = dot(v, v).sqrt();
    if d > 1e-15 {
        v.map(|n| n / d)
    } else {
        [0., 0., 1.]
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Camera {
    pub yaw: f64,
    pub pitch: f64,
    pub zoom: f64,
    pub pan: [f64; 2],
    pub projection: String,
    pub fov: f64,
    pub distance: f64,
    pub equal_scale: bool,
}
impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: -38.,
            pitch: 28.,
            zoom: 1.,
            pan: [0., 0.],
            projection: "orthographic".into(),
            fov: 35.,
            distance: 3.,
            equal_scale: false,
        }
    }
}
impl Camera {
    pub fn validate(&self) -> Result<(), String> {
        if ![
            self.yaw,
            self.pitch,
            self.zoom,
            self.pan[0],
            self.pan[1],
            self.fov,
            self.distance,
        ]
        .iter()
        .all(|v| v.is_finite())
            || self.pitch.abs() > 90.
            || !(0.05..=40.).contains(&self.zoom)
            || self.pan.iter().any(|v| v.abs() > 20.)
            || !(10. ..=100.).contains(&self.fov)
            || !(1.5..=100.).contains(&self.distance)
            || !["orthographic", "perspective"].contains(&self.projection.as_str())
        {
            return Err("Invalid CarbonPlot 3D camera.".into());
        }
        Ok(())
    }
    fn project(&self, q: V3) -> [f64; 4] {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        let x = cy * q[0] - sy * q[1];
        let d = sy * q[0] + cy * q[1];
        let y = cp * q[2] - sp * d;
        let depth = cp * d + sp * q[2];
        let w = if self.projection == "perspective" {
            self.distance - depth
        } else {
            1.
        };
        let factor = if self.projection == "perspective" {
            1. / (self.fov.to_radians() / 2.).tan()
        } else {
            1.
        };
        [x * factor / w, y * factor / w, depth, 1. / w]
    }
}

#[derive(Deserialize)]
struct Series {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    points: Vec<Option<V3>>,
}
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Input {
    series: Vec<Series>,
    matrix: Vec<Vec<Option<f64>>>,
    x_labels: Vec<String>,
    y_labels: Vec<String>,
    labels: [String; 3],
    mode: String,
    log_axes: [bool; 3],
    limits: Option<[[f64; 2]; 3]>,
    camera: Option<Camera>,
}
impl Default for Input {
    fn default() -> Self {
        Self {
            series: vec![],
            matrix: vec![],
            x_labels: vec![],
            y_labels: vec![],
            labels: ["X".into(), "Y".into(), "Z".into()],
            mode: "surface".into(),
            log_axes: [false; 3],
            limits: None,
            camera: None,
        }
    }
}
#[derive(Clone)]
struct Vertex {
    raw: V3,
    q: V3,
    series: usize,
    index: usize,
    normal: V3,
}
#[derive(Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Style {
    mode: String,
    palette: Vec<[u8; 3]>,
    colors: Vec<[u8; 4]>,
    widths: Vec<f64>,
    sizes: Vec<f64>,
    shapes: Vec<String>,
    dashes: Vec<Option<[f64; 2]>>,
    pattern_colors: Vec<Vec<[u8; 4]>>,
    smooth: bool,
    grid: bool,
    minor_grid: bool,
    grid_color: [u8; 4],
    subgrid_color: [u8; 4],
    grid_counts: [usize; 3],
    subdivisions: [usize; 3],
    antialias: bool,
    pixel_ratio: f64,
    viewport: Option<[f64; 4]>,
    grid_config: Option<Value>,
    minor_labels: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            mode: "surface".into(),
            palette: vec![
                [49, 54, 149],
                [69, 117, 180],
                [116, 173, 209],
                [171, 217, 233],
                [224, 243, 248],
                [254, 224, 144],
                [244, 109, 67],
                [165, 0, 38],
            ],
            colors: vec![[37, 99, 235, 255]],
            widths: vec![1.5],
            sizes: vec![7.],
            shapes: vec!["circle".into()],
            dashes: vec![],
            pattern_colors: vec![],
            smooth: true,
            grid: true,
            minor_grid: false,
            grid_color: [148, 163, 184, 90],
            subgrid_color: [148, 163, 184, 50],
            grid_counts: [4; 3],
            subdivisions: [1; 3],
            antialias: true,
            pixel_ratio: 1.,
            viewport: None,
            grid_config: None,
            minor_labels: false,
        }
    }
}
#[derive(Clone)]
struct Projected {
    p: [f64; 4],
    color: [u8; 4],
}
struct Frame {
    width: usize,
    height: usize,
    rect: [f64; 4],
    vertices: Vec<Projected>,
    grid: Vec<([f64; 4], [f64; 4])>,
    minor_grid: Vec<([f64; 4], [f64; 4])>,
    axes: Value,
    style: Style,
    depth: Vec<f32>,
    rgba: Vec<u8>,
    key: String,
}

pub struct Scene3D {
    vertices: Vec<Vertex>,
    triangles: Vec<[usize; 3]>,
    lines: Vec<(usize, usize)>,
    limits: [[f64; 2]; 3],
    log_axes: [bool; 3],
    names: Vec<String>,
    ids: Vec<String>,
    labels: [String; 3],
    categories: [Vec<String>; 3],
    mode: String,
    camera: Camera,
    home: Camera,
    frame: Option<Frame>,
    vertex_colors: Option<(Style, Vec<[u8; 4]>)>,
    generation: u64,
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:297-805
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
impl Scene3D {
    pub fn from_json(input: &str) -> Result<Self, String> {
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
    fn gpu_vertex_color(&self, v: &Vertex, style: &Style) -> [u8; 4] {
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
    fn prepare(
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
                    crate::carbon_plot_axes::main_grid_ticks(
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
                crate::carbon_plot_axes::nice_ticks_with_step(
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

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:806-1180
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
fn weights(p: [f64; 2], a: [f64; 4], b: [f64; 4], c: [f64; 4]) -> Option<[f64; 3]> {
    let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if d.abs() < 1e-12 {
        return None;
    }
    let u = ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / d;
    let v = ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / d;
    let w = 1. - u - v;
    (u >= -1e-9 && v >= -1e-9 && w >= -1e-9).then_some([u, v, w])
}
fn depth(v: &[Projected], ids: [usize; 3], w: [f64; 3]) -> f64 {
    let total = (0..3).map(|i| w[i] * v[ids[i]].p[3]).sum::<f64>();
    (0..3)
        .map(|i| w[i] * v[ids[i]].p[3] * v[ids[i]].p[2])
        .sum::<f64>()
        / total
}
/// One horizontal slice of the frame buffers. Every pixel still receives the
/// same primitives in the same order as a single full-frame pass, so banding is
/// bit-identical to the sequential rasterizer.
struct Band<'a> {
    width: usize,
    height: usize,
    y0: usize,
    y1: usize,
    depth: &'a mut [f32],
    rgba: &'a mut [u8],
}
struct Geo<'a> {
    rect: [f64; 4],
    vertices: &'a [Projected],
}
fn put(b: &mut Band, x: i32, y: i32, z: f64, c: [u8; 4], paint: bool) {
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
fn triangle_rows(g: &Geo, height: usize, ids: [usize; 3]) -> (i32, i32) {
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
fn raster_triangle(g: &Geo, b: &mut Band, ids: [usize; 3], paint: bool) {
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
fn raster_line(g: &Geo, band: &mut Band, a: [f64; 4], b: [f64; 4], color: [u8; 4], width: f64) {
    raster_styled_line(g, band, a, b, color, width, None, &[], 0.);
}
#[allow(clippy::too_many_arguments)]
fn raster_styled_line(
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
fn line_phases(lines: &[(usize, usize)], source: &[Vertex], projected: &[Projected]) -> Vec<f64> {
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
struct Prefilter {
    triangles: Vec<(i32, i32)>,
    lines: Vec<(i32, i32)>,
}
fn line_rows(a: [f64; 4], b: [f64; 4], width: f64) -> (i32, i32) {
    if !(a[1].is_finite() && b[1].is_finite()) || width <= 0. {
        return (i32::MIN, i32::MAX);
    }
    let radius = ((width * 0.5).ceil() as i32).clamp(0, 128);
    (
        a[1].min(b[1]).round() as i32 - radius,
        a[1].max(b[1]).round() as i32 + radius,
    )
}

struct RasterJob<'a> {
    geo: Geo<'a>,
    style: &'a Style,
    grid: &'a [([f64; 4], [f64; 4])],
    minor_grid: &'a [([f64; 4], [f64; 4])],
    triangles: &'a [[usize; 3]],
    lines: &'a [(usize, usize)],
    source: &'a [Vertex],
    phases: &'a [f64],
    shapes: &'a [u8],
}
/// Frames below this many primitives rasterize on one band; fork/join would
/// cost more than it saves.
const RASTER_PARALLEL_MIN_PRIMITIVES: usize = 20_000;

fn render_band(job: &RasterJob, pre: &Prefilter, band: &mut Band) {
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
    if style.mode != "surface" && style.mode != "points" {
        for (index, &(a, b)) in job.lines.iter().enumerate() {
            if let Some(&(low, high)) = pre.lines.get(index) {
                if high < band.y0 as i32 || low >= band.y1 as i32 {
                    continue;
                }
            }
            let series = job.source[a].series;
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
fn raster_into(job: &RasterJob, width: usize, height: usize, bands: usize) -> (Vec<u8>, Vec<f32>) {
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
        crate::parallel::install(|| {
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
                lines: if style.mode != "surface" && style.mode != "points" {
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

fn shape_codes(style: &Style) -> Vec<u8> {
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
                    crate::parallel::worker_count() * 2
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
                    raster_into(&job, f.width, f.height, bands)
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

#[path = "stage3c1_original_gpu.rs"]
pub mod gpu3d;
