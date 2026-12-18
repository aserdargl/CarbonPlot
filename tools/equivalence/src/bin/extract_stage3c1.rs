#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const SCENE: &str = "1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96";
const GPU: &str = "7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc";
const LINTS: &str = "// Preserve original expressions/control flow; ok_expect is in the source parity test.\n#![allow(clippy::collapsible_if, clippy::manual_range_contains, clippy::needless_range_loop, clippy::field_reassign_with_default, clippy::ok_expect)]\n";

fn pure(source: &str) -> String {
    let mut code = String::new();
    for line in source.split_inclusive('\n') {
        let attr = line.trim();
        if matches!(attr, "#[pyclass]" | "#[pymethods]" | "#[new]" | "#[getter]")
            || (attr.starts_with("#[pyo3(") && attr.ends_with(")]"))
        {
            code.push('\n');
        } else {
            code.push_str(line);
        }
    }
    code = code.replace("PyResult<", "Result<");
    for result in ["Self", "Option<Vec<f64>>", "()", "String"] {
        code = code.replace(
            &format!("Result<{result}>"),
            &format!("Result<{result}, String>"),
        );
    }
    code.replace("PyValueError::new_err", "String::from")
        .replace("        py: Python<'_>,\n", "")
        .replace(
            "py.detach(|| self.prepare(camera, width, height, style, key))",
            "self.prepare(camera, width, height, style, key)",
        )
        .replace(
            "fn raster_frame<'py>(&mut self, py: Python<'py>) -> Result<Bound<'py, PyBytes>>",
            "fn raster_frame(&mut self) -> Result<Vec<u8>, String>",
        )
        .replace("            py.detach(|| {", "            {")
        .replace(
            "            });\n        }\n        Ok(PyBytes::new(py, &f.rgba))",
            "            }\n        }\n        Ok(f.rgba.clone())",
        )
        .replace(".map_err(String::from)", "")
        .replace("String::from(e.to_string())", "e.to_string()")
}

fn gpu(extraction: &Extraction) -> io::Result<String> {
    Ok(extraction.part("carbon_plot_gpu3d.rs", GPU, 1, 68)?
        .replace("#[pyfunction]\n", "")
        .replace("pub(crate) fn carbon_plot_gpu3d_payload<'py>(\n    py: Python<'py>, scene: PyRef<'py, CarbonPlotScene3D>, style_json: &str,\n) -> PyResult<(String, Bound<'py, PyBytes>)>", "pub fn payload(\n    scene: &Scene3D, style_json: &str,\n) -> Result<(String, Vec<u8>), String>")
        .replace("PyValueError::new_err", "String::from")
        .replace("let source = &*scene;\n    let (metadata, bytes) = py.detach(|| encode(source, &style));\n    Ok((metadata, PyBytes::new(py, &bytes)))", "Ok(encode(scene, &style))")
        .replace("CarbonPlotScene3D", "Scene3D")
        .replace("//! Binary", "// Binary")
        .replace("String::from(e.to_string())", "e.to_string()"))
}

fn oracle_visibility(source: &str) -> String {
    const METHODS: &[&str] = &[
        "from_json",
        "new",
        "camera_json",
        "depth_ready",
        "ensure_frame",
        "labels_json",
        "gpu_camera_json",
        "navigate_json",
        "frame_json",
        "raster_frame",
        "pick_json",
        "statistics_json",
    ];
    let mut code = String::new();
    for line in source.split_inclusive('\n') {
        let method = line
            .strip_prefix("    fn ")
            .or_else(|| line.strip_prefix("    pub(crate) fn "));
        if let Some(method) = method {
            let end = method
                .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .unwrap_or(method.len());
            if METHODS.contains(&&method[..end]) {
                code.push_str("    pub fn ");
                code.push_str(method);
                continue;
            }
        }
        code.push_str(line);
    }
    code
}

fn raster_visibility(source: &str) -> String {
    let mut inside_struct = false;
    let mut code = String::new();
    for line in source.split_inclusive('\n') {
        if line.starts_with("struct ") {
            inside_struct = true;
        } else if line.starts_with('}') {
            inside_struct = false;
        }
        if ["fn ", "struct ", "const "]
            .iter()
            .any(|prefix| line.starts_with(prefix))
        {
            code.push_str("pub(super) ");
            code.push_str(line);
        } else if let Some(field) = line.strip_prefix("    ").filter(|_| inside_struct) {
            if field
                .split_once(": ")
                .is_some_and(|(name, _)| name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))
            {
                code.push_str("    pub(super) ");
                code.push_str(field);
            } else {
                code.push_str(line);
            }
        } else {
            code.push_str(line);
        }
    }
    code
}

fn main() -> io::Result<()> {
    let extraction = Extraction::from_args("extract_stage3c1")?;
    for (name, digest) in [
        (
            "test_carbon_plot_3d_raster_golden.py",
            "f38d0865ef387c7775ec08806dabb9c00f59c19e6e6ef164dea2573de4d87981",
        ),
        (
            "test_carbon_plot_3d_retention.py",
            "d98433c2fbc557e1007271f5eb402323d0b2ae61ad784e039a47ae6dbbfc2279",
        ),
        (
            "test_carbon_gpu3d_payload.py",
            "e71667038aed336690d54569d82936f29878dbd8901385db2a73a8fe127deba4",
        ),
        (
            "test_carbon_plot_3d.py",
            "7ec4cd00931fcd1b83bcc14abf1ceee193415b34d0881af006c55f68282fb181",
        ),
        (
            "test_carbon_plot_stability.py",
            "b37ef79b63cde5a7e2c2ec038569d37be0e24194494183dbc1694c154841ab4d",
        ),
    ] {
        extraction.verify_test(name, digest)?;
    }
    let part = |first, last| extraction.part("carbon_plot_3d.rs", SCENE, first, last);
    let shared = part(6, 296)?.replace("#[pyclass]\n", "");
    let topology = pure(&part(297, 805)?);
    let raster = part(806, 1180)?;
    let api = pure(&part(1181, 1448)?);
    let tests = part(1449, 1532)?;
    let oracle = format!("{LINTS}#![allow(dead_code)]\n{shared}{topology}{raster}{api}")
        .replace("CarbonPlotScene3D", "Scene3D");
    let gpu = gpu(&extraction)?;
    extraction.output_without_children(
        "tools/equivalence/src/stage3c1_original_scene.rs",
        &format!(
            "{}#[path=\"stage3c1_original_gpu.rs\"]\npub mod gpu3d;\n",
            oracle_visibility(&oracle)
        ),
    )?;
    extraction.output_without_children("tools/equivalence/src/stage3c1_original_gpu.rs", &gpu)?;

    let shared = shared
        .replace("CarbonPlotScene3D", "Scene3D")
        .replace("pub(crate)", "pub")
        .replace(
            "pub struct Scene3D {",
            "pub struct Scene3D {\n    executor: crate::executor::Executor,",
        );
    let mut topology = topology.replace("CarbonPlotScene3D", "Scene3D")
        .replace("crate::carbon_plot_axes::", "crate::axes::")
        .replace("pub(crate) fn from_json(input: &str) -> Result<Self, String> {", r#"pub fn from_json(input: &str) -> Result<Self, String> {
        Self::with_executor(input, crate::executor::Executor::with_available_workers().map_err(|e| e.to_string())?)
    }
    pub fn with_executor(input: &str, executor: crate::executor::Executor) -> Result<Self, String> {"#)
        .replace("let mut result = Self {", "let mut result = Self {\n            executor,");
    for name in ["gpu_vertex_color", "prepare"] {
        topology = topology.replace(
            &format!("    fn {name}"),
            &format!("    pub(super) fn {name}"),
        );
    }
    let api = api
        .replace("CarbonPlotScene3D", "Scene3D")
        .replace("\n    fn ", "\n    pub fn ")
        .replace(
            "crate::parallel::worker_count()",
            "self.executor.worker_count()",
        )
        .replace(
            "raster_into(&job, f.width, f.height, bands)",
            "raster_into(&job, f.width, f.height, bands, &self.executor)",
        );
    let raster = raster
        .replace(
            "bands: usize) ->",
            "bands: usize, executor: &crate::executor::Executor) ->",
        )
        .replace("crate::parallel::install(", "executor.install(");
    let tests = tests
        .replace("CarbonPlotScene3D", "Scene3D")
        .replace("frame.height, 1)", "frame.height, 1, &scene.executor)")
        .replace(
            "frame.height, bands)",
            "frame.height, bands, &scene.executor)",
        );
    extraction.output_without_children("crates/carbonplot-core/src/scene3d/mod.rs",
        &format!("{LINTS}{shared}\nmod topology;\nmod api;\nmod raster;\nuse raster::*;\n#[path=\"../gpu3d.rs\"]\npub mod gpu3d;\n{tests}"))?;
    for (name, body) in [
        ("topology", topology),
        ("raster", raster_visibility(&raster)),
        ("api", api),
    ] {
        extraction.output_without_children(
            &format!("crates/carbonplot-core/src/scene3d/{name}.rs"),
            &format!("use super::*;\n{body}"),
        )?;
    }
    extraction.output_without_children("crates/carbonplot-core/src/gpu3d.rs", &gpu)?;
    println!("PASS: stage3c1 source hashes and rustfmt-normalized boundary extraction");
    Ok(())
}
