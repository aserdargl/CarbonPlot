//! 3D surface, wireframe, line, and point scene preparation and rendering.
//!
//! Provides [`Scene3D`] and [`Camera`] for matrix or XYZ series geometry, camera navigation, projection, rasterization, and frame inspection.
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
use crate::Error;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;

type V3 = [f64; 3];

pub fn series_style<'a>(
    shape: &'a str,
    logical_size: [f64; 2],
    alpha: u8,
    accents: &[[u8; 3]],
    ratio: f64,
) -> (&'a str, [f64; 2], Vec<[u8; 4]>) {
    let shape = if shape == "none" { "circle" } else { shape };
    let size = logical_size.map(|value| value * ratio);
    let shades = accents.iter().map(|&[r, g, b]| [r, g, b, alpha]).collect();
    (shape, size, shades)
}

pub fn xyz_mode(plot_type: Option<i64>) -> &'static str {
    match plot_type {
        Some(0) => "lines",
        Some(1) => "points",
        Some(12) => "wireframe",
        _ => "line_points",
    }
}

/// Preserve source slots, including invalid and missing samples, when preparing a polyline.
pub fn indexed_xyz_slots(rows: &[(isize, bool)]) -> Result<Vec<Option<usize>>, &'static str> {
    let mut slots = Vec::new();
    let last = rows.iter().map(|(source, _)| *source).max().unwrap_or(-1);
    let count = if last < 0 { 0 } else { last as usize + 1 };
    slots
        .try_reserve_exact(count)
        .map_err(|_| "XYZ source indices exceed the available storage")?;
    slots.resize(count, None);
    for (index, &(source, valid)) in rows.iter().enumerate() {
        if !valid {
            continue;
        }
        let slot = if source < 0 {
            count.checked_sub(source.unsigned_abs())
        } else {
            Some(source as usize)
        };
        let slot = slot
            .and_then(|slot| slots.get_mut(slot))
            .ok_or("XYZ source index is outside the series")?;
        *slot = Some(index);
    }
    Ok(slots)
}

#[cfg(test)]
#[test]
fn xyz_slots_keep_gaps_and_use_the_last_valid_duplicate() {
    assert_eq!(
        indexed_xyz_slots(&[(2, true), (0, true), (2, false), (2, true), (5, false)]),
        Ok(vec![Some(1), None, Some(3), None, None, None]),
    );
}

pub fn matrix_axis_limit_offsets(
    numeric: [bool; 2],
    manual_view: bool,
    linked: [bool; 2],
) -> Option<[Option<usize>; 2]> {
    let offsets = std::array::from_fn(|axis| {
        (numeric[axis] && (manual_view || linked[axis])).then_some(axis * 2)
    });
    offsets.iter().any(Option::is_some).then_some(offsets)
}

/// Project an axis value using the reciprocal clip W stored at each endpoint.
pub fn project_category_tick(
    start: [f64; 4],
    end: [f64; 4],
    [low, high]: [f64; 2],
    value: f64,
) -> Result<Option<[f64; 2]>, &'static str> {
    if !(low <= value && value <= high) {
        return Ok(None);
    }
    if high == low {
        return Err("float division by zero");
    }
    let t = (value - low) / (high - low);
    let w = (1. - t) * end[3] + t * start[3];
    if w == 0. {
        return Err("float division by zero");
    }
    let s = t * start[3] / w;
    Ok(Some(std::array::from_fn(|i| {
        start[i] + s * (end[i] - start[i])
    })))
}

/// Keep major ticks first, suppressing minor ticks within 45 logical pixels of a painted tick.
pub fn visible_axis_ticks(ticks: &[([f64; 2], bool)], ratio: f64) -> Vec<(usize, [f64; 2])> {
    let mut visible = Vec::<(usize, [f64; 2])>::new();
    for minor in [false, true] {
        for (index, &(pixel, is_minor)) in ticks.iter().enumerate() {
            if minor != is_minor {
                continue;
            }
            let point = [pixel[0] / ratio, pixel[1] / ratio];
            if minor
                && visible.iter().any(|(_, other)| {
                    (point[0] - other[0]).abs() + (point[1] - other[1]).abs() < 45.
                })
            {
                continue;
            }
            visible.push((index, point));
        }
    }
    visible
}

pub fn colorbar_layout(
    size: [f64; 2],
    widest_label: f64,
    label_count: usize,
) -> (f64, [f64; 4], Vec<f64>) {
    let height = (size[1] - 165.).max(50.);
    let label_width = widest_label.ceil() + 3.;
    let bar = [size[0] - label_width - 29., 70., 12., height];
    let ticks = (0..label_count)
        .map(|i| (70. + height) - height * i as f64 / 4.)
        .collect();
    (label_width, bar, ticks)
}

fn axis_tick_label_distance(font_height: f64) -> f64 {
    (font_height / 2. + 3.).max(15.)
}

pub fn axis_tick_label_box(
    vertical: bool,
    [x, y]: [f64; 2],
    normal: [f64; 2],
    [text_width, font_height]: [f64; 2],
) -> ([f64; 4], bool) {
    let width = (text_width + 6.).max(60.);
    let height = font_height + 2.;
    let right_aligned = vertical && normal[0] < -0.65;
    let [left, top] = if right_aligned {
        [x - width - 10., y - height / 2.]
    } else {
        let distance = axis_tick_label_distance(font_height);
        [
            x + normal[0] * distance - width / 2.,
            y + normal[1] * distance - height / 2.,
        ]
    };
    ([left, top, width, height], right_aligned)
}

pub fn axis_title_placement(
    vertical: bool,
    center: [f64; 2],
    normal: [f64; 2],
    gap: f64,
    [tick_width, tick_height]: [f64; 2],
    refined_title: Option<[f64; 2]>,
) -> ([f64; 2], f64) {
    let mut distance: f64 = if vertical { 75. } else { 36. };
    let mut width: f64 = 170.;
    if let Some([title_width, title_height]) = refined_title {
        width = width.max(title_width + 6.);
        if !vertical {
            let clearance = axis_tick_label_distance(tick_height)
                + (normal[0].abs() * (tick_width + title_width)
                    + normal[1].abs() * (tick_height + title_height))
                    / 2.;
            distance = distance.max(clearance + 4.);
        }
    }
    let distance = distance + gap - 2.;
    (
        std::array::from_fn(|i| center[i] + normal[i] * distance),
        width,
    )
}

pub fn fit_axis_title(
    vertical: bool,
    mut center: [f64; 2],
    title_width: f64,
    canvas_size: [f64; 2],
) -> [f64; 2] {
    if title_width > 170. {
        let axis = usize::from(vertical);
        let span = canvas_size[axis];
        let half = span.min(title_width) / 2.;
        center[axis] = center[axis].min(span - half).max(half);
    }
    center
}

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
pub fn validate_view(value: Value) -> crate::Result<Value> {
    let state: ViewState =
        serde_json::from_value(value).map_err(|e| Error::Scene3D(e.to_string()))?;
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
        return Err(Error::Scene3D("Invalid 3D render mode".into()));
    }
    serde_json::to_value(state).map_err(|e| Error::Scene3D(e.to_string()))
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
fn colliding_labels(values: &[f64], labels: &[String]) -> bool {
    let mut displayed = HashMap::with_capacity(labels.len());
    values.iter().zip(labels).any(|(&value, label)| {
        displayed
            .insert(label, value)
            .is_some_and(|previous| previous != value)
    })
}

#[derive(Clone, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct MainTickLabels {
    powers: [i32; 3],
    digits: usize,
}

struct AxisTickLabels {
    labels: Vec<String>,
    offset: Option<f64>,
    refined_power: Option<i32>,
}

impl AxisTickLabels {
    fn title(&self, title: &str) -> String {
        self.offset.map_or_else(
            || title.to_owned(),
            |origin| format!("{title} ({origin:+e})"),
        )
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view_up: Option<V3>,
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
            view_up: None,
        }
    }
}
impl Camera {
    pub fn validate(&self) -> crate::Result<()> {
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
            || self
                .view_up
                .is_some_and(|up| !up.iter().all(|v| v.is_finite()) || dot(up, up) < 1e-20)
            || self.pitch.abs() > 90.
            || !(0.05..=40.).contains(&self.zoom)
            || self.pan.iter().any(|v| v.abs() > 20.)
            || !(10. ..=100.).contains(&self.fov)
            || !(1.5..=100.).contains(&self.distance)
            || !["orthographic", "perspective"].contains(&self.projection.as_str())
        {
            return Err(Error::Scene3D("Invalid CarbonPlot 3D camera.".into()));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct Series {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    points: Vec<Option<V3>>,
    #[serde(skip)]
    source_indices: Option<Vec<usize>>,
    #[serde(default)]
    triangles: Option<Vec<[usize; 3]>>,
    #[serde(default)]
    segments: Option<Vec<[usize; 2]>>,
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
    matrix_axis_limits: [Option<[f64; 2]>; 2],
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
            matrix_axis_limits: [None, None],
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
    sample: bool,
}
#[derive(Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
struct Style {
    mode: String,
    palette: Vec<[u8; 3]>,
    colors: Vec<[u8; 4]>,
    solid_surfaces: bool,
    line_series: Vec<usize>,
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
    main_tick_labels: Option<MainTickLabels>,
    annotation_samples: Vec<[usize; 2]>,
    annotation_x_boundaries: Vec<f64>,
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
            solid_surfaces: false,
            line_series: vec![],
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
            main_tick_labels: None,
            annotation_samples: Vec::new(),
            annotation_x_boundaries: Vec::new(),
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
    colorbar_labels: Option<Vec<String>>,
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
    sample_count: usize,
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
    #[test]
    fn matrix_box_clips_faces_and_lines_and_keeps_original_sample_indices() {
        let request = json!({
            "matrix":[[1,2,4],[2,4,9],[5,7,11]],
            "x_labels":["1","3","9"], "y_labels":["2","4","8"],
            "matrix_axis_limits":[[2.,7.],[3.,5.]]
        });
        let mut scene = super::Scene3D::new(&request.to_string()).unwrap();
        assert_eq!(scene.sample_count, 9);
        assert!(!scene.triangles.is_empty());
        assert!(!scene.lines.is_empty());
        for index in scene
            .triangles
            .iter()
            .flatten()
            .copied()
            .chain(scene.lines.iter().flat_map(|&(a, b)| [a, b]))
        {
            let [x, y, _] = scene.vertices[index].raw;
            assert!((2.0..=7.0).contains(&x) && (3.0..=5.0).contains(&y));
        }
        let packet: Value = serde_json::from_str(
            &scene
                .frame_json(
                    &scene.camera_json(),
                    500,
                    400,
                    r#"{"mode":"surface"}"#,
                    true,
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(packet["samples"].as_array().unwrap().len(), 1);
        assert_eq!(packet["samples"][0]["source_index"], 4);
        assert_eq!(packet["point_count"], 9);
        assert!(!scene.raster_frame().unwrap().is_empty());
    }

    #[test]
    fn projects_requested_source_indices_beyond_the_screen_packet() {
        let points: Vec<_> = (0..5000).map(|i| [i as f64, (i % 17) as f64, 0.]).collect();
        let request = json!({"series": [{"name": "Series", "points": points}], "mode": "points"});
        let mut scene = super::Scene3D::new(&request.to_string()).unwrap();
        let packet: Value = serde_json::from_str(
            &scene
                .frame_json(
                    &scene.camera_json(),
                    500,
                    400,
                    r#"{"mode":"points","annotation_samples":[[0,4500],[0,9999]]}"#,
                    false,
                )
                .unwrap(),
        )
        .unwrap();
        assert_eq!(packet["samples"].as_array().unwrap().len(), 4096);
        let annotations = packet["annotation_samples"].as_array().unwrap();
        assert_eq!(annotations.len(), 1);
        assert_eq!(annotations[0]["source_index"], 4500);
        assert_eq!(annotations[0]["xyz"], json!([4500., 12., 0.]));
    }

    use super::*;
    #[test]
    fn projects_x_boundaries_at_their_physical_log_axis_position() {
        let mut scene = Scene3D::new(
            r#"{"series":[{"points":[[1,0,0],[10,0,0],[100,5,4]]}],"mode":"points","log_axes":[true,false,false]}"#,
        ).unwrap();
        let style = r#"{"mode":"points","annotation_x_boundaries":[10,0,101]}"#;
        for camera in [
            scene.camera_json(),
            scene.navigate_json("orbit", 80., 30.).unwrap(),
        ] {
            let packet: Value =
                serde_json::from_str(&scene.frame_json(&camera, 500, 400, style, false).unwrap())
                    .unwrap();
            assert_eq!(
                packet["annotation_x_boundaries"][0][0],
                packet["samples"][1]["point"]
            );
            assert!(packet["annotation_x_boundaries"][1].is_null());
            assert!(packet["annotation_x_boundaries"][2].is_null());
        }
    }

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
