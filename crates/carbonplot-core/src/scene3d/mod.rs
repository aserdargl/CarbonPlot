// Preserve original expressions/control flow; ok_expect is in the source parity test.
#![allow(
    clippy::collapsible_if,
    clippy::manual_range_contains,
    clippy::needless_range_loop,
    clippy::field_reassign_with_default,
    clippy::ok_expect
)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:6-296
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

type V3 = [f64; 3];

/// One physical raster budget for screen DPI, vector embedding and interaction.
pub fn raster_plan(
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
pub struct ViewState {
    camera: Camera,
    material: Option<String>,
    lighting: bool,
}
pub fn validate_view(value: Value) -> Result<Value, String> {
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
pub struct Camera {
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
    executor: crate::executor::Executor,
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

mod api;
mod raster;
mod topology;
use raster::*;
#[path = "../gpu3d.rs"]
pub mod gpu3d;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_3d.rs:1449-1532
// Source file SHA-256: 1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn holes_are_not_invented_measurements() {
        let s = Scene3D::from_json(r#"{"matrix":[[1,2,3],[4,null,6],[7,8,9]]}"#).unwrap();
        assert_eq!(s.vertices.len(), 8);
        assert_eq!(s.triangles.len(), 0);
    }
    #[test]
    fn camera_validation_and_constant_large_origin() {
        let s = Scene3D::from_json(
            r#"{"series":[{"points":[[1000000000,1,3],[1000000001,1,3]]}],"mode":"points"}"#,
        )
        .unwrap();
        assert_eq!(s.vertices.len(), 2);
        assert!(s.limits.iter().all(|p| p[0] < p[1]));
        let mut c = Camera::default();
        c.zoom = f64::NAN;
        assert!(c.validate().is_err());
    }
    #[test]
    fn nulls_break_lines() {
        let s = Scene3D::from_json(
            r#"{"series":[{"points":[[0,0,0],null,[1,1,1],[2,1,1]]}],"mode":"lines"}"#,
        )
        .unwrap();
        assert_eq!(s.lines.len(), 1);
        assert_eq!(s.vertices[1].index, 2);
    }
    #[test]
    fn surface_is_measured_adjacency() {
        let s = Scene3D::from_json(r#"{"matrix":[[1,2],[3,4]]}"#).unwrap();
        assert_eq!(s.triangles.len(), 2);
        assert_eq!(s.lines.len(), 4);
    }
    fn parity_scene(mode: &str) -> (Scene3D, Style) {
        let mut rows = Vec::new();
        for y in 0..40 {
            let row: Vec<String> = (0..40)
                .map(|x| {
                    format!(
                        "{:.6}",
                        ((x as f64) * 0.31).sin() * ((y as f64) * 0.23).cos() * 4.0
                            + x as f64 * 0.05
                    )
                })
                .collect();
            rows.push(format!("[{}]", row.join(",")));
        }
        // Geometry mode "surface" always; only the paint style mode varies.
        let json = format!(r#"{{"matrix":[{}],"mode":"surface"}}"#, rows.join(","));
        let scene = Scene3D::from_json(&json).ok().expect("valid parity scene");
        let style = Style {
            mode: mode.into(),
            minor_grid: true,
            ..Style::default()
        };
        (scene, style)
    }
    #[test]
    fn banded_raster_is_bit_identical_to_the_single_pass() {
        for mode in [
            "surface",
            "surface_wire",
            "hidden_line",
            "line_points",
            "points",
            "lines",
        ] {
            let (mut scene, style) = parity_scene(mode);
            scene
                .prepare(Camera::default(), 211, 157, style, format!("parity-{mode}"))
                .unwrap();
            let frame = scene.frame.as_ref().unwrap();
            let phases = line_phases(&scene.lines, &scene.vertices, &frame.vertices);
            let shapes = shape_codes(&frame.style);
            let job = RasterJob {
                geo: Geo {
                    rect: frame.rect,
                    vertices: &frame.vertices,
                },
                style: &frame.style,
                grid: &frame.grid,
                minor_grid: &frame.minor_grid,
                triangles: &scene.triangles,
                lines: &scene.lines,
                source: &scene.vertices,
                phases: &phases,
                shapes: &shapes,
            };
            let (rgba_one, depth_one) =
                raster_into(&job, frame.width, frame.height, 1, &scene.executor);
            assert!(rgba_one.iter().any(|v| *v != 0), "{mode} rendered nothing");
            for bands in [2, 3, 7, 16, 157, 400] {
                let (rgba, depth) =
                    raster_into(&job, frame.width, frame.height, bands, &scene.executor);
                assert!(rgba == rgba_one, "{mode}: rgba differs with {bands} bands");
                assert!(
                    depth
                        .iter()
                        .zip(&depth_one)
                        .all(|(a, b)| a.to_bits() == b.to_bits()),
                    "{mode}: depth differs with {bands} bands"
                );
            }
        }
    }
}
