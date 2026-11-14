// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_gpu3d.rs:1-68
// Source file SHA-256: 7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc
// Binary GPU presentation of the retained CPU scene. Scientific values stay f64.
use super::*;

pub fn payload(scene: &Scene3D, style_json: &str) -> Result<(String, Vec<u8>), String> {
    let style: Style = serde_json::from_str(style_json).map_err(|e| e.to_string())?;
    if style.palette.len() < 2
        || ![
            "surface",
            "surface_wire",
            "wireframe",
            "hidden_line",
            "points",
            "lines",
            "line_points",
        ]
        .contains(&style.mode.as_str())
    {
        return Err(String::from("Unsupported GPU material or palette"));
    }
    if style.colors.iter().any(|c| c[3] != 255)
        || style.dashes.iter().any(Option::is_some)
        || style.pattern_colors.iter().any(|c| !c.is_empty())
        || style.shapes.iter().any(|s| s != "circle")
        || style
            .sizes
            .iter()
            .any(|s| !s.is_finite() || *s < 0. || *s > 100.)
        || style.sizes.windows(2).any(|s| s[0] != s[1])
    {
        return Err(String::from(
            "GPU preview does not support this marker, opacity or line pattern; use CPU",
        ));
    }
    if scene.vertices.len() > u32::MAX as usize
        || scene.vertices.iter().any(|v| {
            v.index > u32::MAX as usize
                || v.series > u32::MAX as usize
                || v.q.iter().any(|q| !(*q as f32).is_finite())
        })
    {
        return Err(String::from(
            "GPU coordinate or identity exceeds binary range",
        ));
    }
    Ok(encode(scene, &style))
}

fn encode(scene: &Scene3D, style: &Style) -> (String, Vec<u8>) {
    let n = scene.vertices.len();
    let mut bytes = Vec::with_capacity(n * 68 + scene.triangles.len() * 12 + scene.lines.len() * 8);
    for v in &scene.vertices {
        for q in v.q {
            bytes.extend_from_slice(&(q as f32).to_le_bytes());
        }
    }
    let colors = bytes.len();
    for v in &scene.vertices {
        for c in scene.gpu_vertex_color(v, style).iter().take(3) {
            bytes.extend_from_slice(&(*c as f32 / 255.).to_le_bytes());
        }
    }
    let raw = bytes.len();
    for v in &scene.vertices {
        for value in v.raw {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    let identities = bytes.len();
    for v in &scene.vertices {
        for id in [v.series, v.index] {
            bytes.extend_from_slice(&(id as u32).to_le_bytes());
        }
    }
    let triangles = bytes.len();
    for face in &scene.triangles {
        for id in face {
            bytes.extend_from_slice(&(*id as u32).to_le_bytes());
        }
    }
    let lines = bytes.len();
    for (a, b) in &scene.lines {
        for id in [a, b] {
            bytes.extend_from_slice(&(*id as u32).to_le_bytes());
        }
    }
    let normals = bytes.len();
    for v in &scene.vertices {
        for value in v.normal {
            bytes.extend_from_slice(&(value as f32).to_le_bytes());
        }
    }
    let ticks: Vec<_> = (0..3)
        .map(|axis| {
            (0..=4)
                .map(|i| {
                    let t = i as f64 / 4.;
                    let mut coordinate =
                        scene.limits[axis][0] + t * (scene.limits[axis][1] - scene.limits[axis][0]);
                    if !scene.categories[axis].is_empty() {
                        coordinate = coordinate.round();
                    }
                    let value = coordinate;
                    let value = if scene.log_axes[axis] {
                        10_f64.powf(value)
                    } else {
                        value
                    };
                    let label = scene.categories[axis]
                        .get(coordinate as usize)
                        .cloned()
                        .unwrap_or_else(|| axis_tick_label(value));
                    json!({"position": (coordinate - scene.limits[axis][0]) /
            (scene.limits[axis][1] - scene.limits[axis][0]) - 0.5, "label": label})
                })
                .collect::<Vec<_>>()
        })
        .collect();
    (json!({"version":1,"vertices":n,"byteLength":bytes.len(),"offsets":{
        "positions":0,"colors":colors,"raw":raw,"identities":identities,
        "triangles":triangles,"lines":lines,"normals":normals},"triangleIndices":scene.triangles.len()*3,
        "lineIndices":scene.lines.len()*2,"mode":style.mode,"labels":scene.labels,
        "names":scene.names,"ticks":ticks,"palette":style.palette,
        "lighting":style.smooth,"pointSize":style.sizes.first().copied().unwrap_or(7.),
        "limits":scene.limits,"logAxes":scene.log_axes}).to_string(), bytes)
}
