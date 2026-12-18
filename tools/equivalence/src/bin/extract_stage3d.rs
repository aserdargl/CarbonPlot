#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const WORKBOOK: &str = "5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6";
const LAYOUT: &str = "1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35";
const TRANSPORT: &str = "d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037";
const BOUNDARY: &str = "type Result<T> = std::result::Result<T, String>;\nfn message(s: impl ToString) -> String { s.to_string() }\n";
const MENU: &str = r#"    pub fn sheet_tab_commands(&self, id: &str) -> Vec<(String, bool)> {
        if !self.document.sheets.iter().any(|s| s.id == id) { return vec![]; }
        vec![("rename".into(), true), ("close".into(), self.document.sheets.len() > 1)]
    }
"#;

fn neutral(source: &str) -> String {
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
    code = code
        .replace("use pyo3::exceptions::PyValueError;\n", "")
        .replace("use pyo3::prelude::*;\n", "")
        .replace("PyResult<", "Result<")
        .replace("PyValueError::new_err", "message");
    for result in ["()", "Value", "&mut Sheet"] {
        code = code.replace(
            &format!("Result<{result}, String>"),
            &format!("std::result::Result<{result}, String>"),
        );
    }
    for (old, new) in [
        ("carbon_plot_coordinates", "coordinates"),
        ("carbon_plot_main", "main_plot"),
        ("carbon_plot_axes", "axes"),
        ("carbon_plot_science", "science"),
        ("carbon_plot_picking", "picking"),
        ("carbon_plot_paint", "paint"),
        ("carbon_plot_labels", "labels"),
        ("carbon_plot_3d", "scene3d"),
    ] {
        code = code
            .replace(&format!("super::{old}"), &format!("crate::{new}"))
            .replace(&format!("crate::{old}"), &format!("crate::{new}"));
    }
    code.replace("super::carbon_plot::", "crate::analysis::")
        .replace("CarbonPlotScene3D", "Scene3D")
}

fn write_workbook(extraction: &Extraction) -> io::Result<()> {
    let part = |first, last| extraction.part("carbon_plot_workbook.rs", WORKBOOK, first, last);
    let tests = part(509, 648)?
        .replace("CarbonPlotWorkbook", "WorkbookCore")
        .replace(
            "sheet_tab_menu(&first, \"EN\")",
            "sheet_tab_commands(&first)",
        )
        .replace(
            "sheet_tab_menu(&first, \"TR\")",
            "sheet_tab_commands(&first)",
        )
        .replace(
            "sheet_tab_menu(\"missing\", \"EN\")",
            "sheet_tab_commands(\"missing\")",
        )
        .replace(
            "(\"rename\".into(), \"Rename\".into(), true)",
            "(\"rename\".into(), true)",
        )
        .replace(
            "(\"close\".into(), \"Close\".into(), false)",
            "(\"close\".into(), false)",
        )
        .replace(
            "(\"close\".into(), \"Kapat\".into(), true)",
            "(\"close\".into(), true)",
        );
    extraction.output_without_children(
        "crates/carbonplot-core/src/workbook/model.rs",
        &neutral(&part(3, 309)?),
    )?;
    extraction.output_without_children(
        "crates/carbonplot-core/src/workbook/ranges.rs",
        &neutral(&part(316, 431)?),
    )?;
    let model = neutral(&part(311, 314)?).replace("CarbonPlotWorkbook", "WorkbookCore");
    let api = neutral(&part(453, 507)?).replace("CarbonPlotWorkbook", "WorkbookCore");
    extraction.output_without_children("crates/carbonplot-core/src/workbook/mod.rs", &format!(
        "{BOUNDARY}include!(\"model.rs\");\ninclude!(\"ranges.rs\");\n{model}impl WorkbookCore {{\n{MENU}{api}\nimpl Default for WorkbookCore {{ fn default()->Self {{ Self::new() }} }}\n{tests}"
    ))
}

fn write_layout(extraction: &Extraction, all: bool) -> io::Result<()> {
    let part = |first, last| extraction.part("carbon_plot_layout.rs", LAYOUT, first, last);
    let points = extraction
        .part("carbon_plot_transport.rs", TRANSPORT, 14, 32)?
        .replace("pub(crate)", "pub")
        .replace("CarbonPlotPoints", "OwnedPoints");
    let point_api = r#"
    pub fn len(&self) -> usize { self.points.len() }
    pub fn is_empty(&self) -> bool { self.points.is_empty() }
    pub fn get(&self, index: usize) -> Option<Value> {
        let &(source, [x,y]) = self.points.get(index)?;
        Some(serde_json::json!({"x":x,"y":y,"raw_y":y,"source_index":source,
            "row_identity":self.identities.get(source),"col_index":source,"x_label":x.to_string()}))
    }
}
"#;
    extraction.output_without_children(
        "crates/carbonplot-core/src/layout/points.rs",
        &format!("use serde_json::Value;\n#[derive(Clone, Debug)]\n{points}{point_api}"),
    )?;
    extraction.output_without_children(
        "crates/carbonplot-core/src/presentation.rs",
        &format!(
            "use serde_json::Value;\npub fn presentation_profile(theme: &str) -> Value {{\n{}",
            part(863, 894)?
        ),
    )?;
    let model = neutral(&part(3, 836)?);
    extraction.output_without_children("crates/carbonplot-core/src/layout/model.rs", &model)?;
    extraction.output_without_children(
        "crates/carbonplot-core/src/layout/tests.rs",
        &format!("use super::*;\n{}", neutral(&part(1814, 2083)?)),
    )?;

    let mut api = neutral(&part(1652, 1812)?)
        .replace("CarbonPlotLayout", "LayoutCore")
        .replace("            main_transport_conversions: 0,\n", "")
        .replace("            main_points: Vec::new(),\n", "")
        .replace("            main_input_digest: None,\n", "");
    let snapshot = neutral(&part(895, 915)?);
    let mut fields = r#"pub struct LayoutCore {
    document: Document,
    main_request: Option<Value>, main_result: Option<Value>,
    main_paths: crate::main_plot::MainPaths,
    main_pick_index: Option<crate::picking::PickIndex>, main_generation: u64,
}
"#;
    let mut modules = "";
    if all {
        let policy = neutral(&(part(918, 951)? + &part(1085, 1144)? + &part(1268, 1651)?))
            .replace("        self.main_input_digest = None;\n", "")
            .replace("pub fn axis_plan_json(&self, request_json: &str)", "pub fn axis_plan_json(&self, request_json: &str, units: &dyn crate::units::UnitResolver)")
            .replace("pub fn science_plan_json(&self, request_json: &str)", "pub fn science_plan_json(&self, request_json: &str, units: &dyn crate::units::UnitResolver)")
            .replace("compute_axis_plan(&request)", "compute_axis_plan(&request, units)")
            .replace("compute_science_plan(&request)", "compute_science_plan(&request, units)");
        extraction.output_without_children(
            "crates/carbonplot-core/src/layout/policy.rs",
            &format!("use super::*;\nimpl LayoutCore {{\n{policy}}}\n"),
        )?;
        let style = neutral(&part(954, 1012)?)
            .replace("        py: Python<'_>,\n", "")
            .replace("&Bound<'_, PyAny>", "Value")
            .replace("Result<Py<PyAny>>", "Result<Value>")
            .replace("        self.main_input_digest = None;\n", "");
        let mut style: String = style
            .split_inclusive('\n')
            .filter(|line| {
                !["config", "styles"].iter().any(|name| {
                    line.starts_with(&format!(
                        "        let {name} = crate::carbon_plot_transport::from_python("
                    ))
                })
            })
            .collect();
        let end = style
            .find("        let output = crate::carbon_plot_transport::to_python_render")
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "style transport boundary differs",
                )
            })?;
        style.truncate(end);
        style.push_str("        Ok(result.clone())\n    }\n");
        extraction.output_without_children(
            "crates/carbonplot-core/src/layout/style.rs",
            &format!("use super::*;\nimpl LayoutCore {{\n{style}}}\n"),
        )?;
        modules = "mod policy;\nmod retained;\nmod style;\npub mod points;\n";
        extraction.output_without_children("tools/equivalence/src/stage3d_original_layout.rs", &format!(
            "#![allow(dead_code)]\n{BOUNDARY}use crate::presentation::presentation_profile;\n{model}{snapshot}{fields}impl LayoutCore {{\n{api}impl LayoutCore {{\n{policy}{style}}}\n"
        ))?;
        let workbook =
            |first, last| extraction.part("carbon_plot_workbook.rs", WORKBOOK, first, last);
        let original = neutral(&workbook(1, 431)?).replace("CarbonPlotWorkbook", "WorkbookCore");
        extraction.output_without_children(
            "tools/equivalence/src/stage3d_original_workbook.rs",
            &format!(
                "#![allow(dead_code)]\n{BOUNDARY}{original}impl WorkbookCore {{\n{MENU}{}",
                neutral(&workbook(453, 507)?)
            ),
        )?;
        extraction.output_without_children(
            "tools/equivalence/src/stage3d_original_presentation.rs",
            &format!(
                "use serde_json::Value;\n{}",
                part(852, 894)?.replace("pub(crate)", "pub")
            ),
        )?;
    } else {
        api = api
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("            main_"))
            .collect();
        fields = "pub struct LayoutCore { document: Document }\n";
    }
    extraction.output_without_children("crates/carbonplot-core/src/layout/mod.rs", &format!(
        "{BOUNDARY}use crate::presentation::presentation_profile;\ninclude!(\"model.rs\");\n{snapshot}{fields}impl LayoutCore {{\n{api}\nimpl Default for LayoutCore {{ fn default()->Self {{ Self::new() }} }}\n{modules}#[cfg(test)]\n#[path=\"tests.rs\"] mod source_tests;\n"
    ))
}

fn main() -> io::Result<()> {
    let (extraction, stage) =
        Extraction::with_stage("extract_stage3d", &["all", "workbook", "layout"])?;
    let stage = stage.as_deref().unwrap_or("all");
    for (name, hash) in [
        (
            "assignment_menu",
            "35a72a83663a52b93ff7d8db3ca330bdcc647ba68c3067db44d11055d1938aa7",
        ),
        (
            "multiplot",
            "b98ad56b4901cef2a2bf85cd64c3714ad0348394ee03fb22ffa35d971a71112a",
        ),
        (
            "range_highlights",
            "cd74c4f0988a3fc0e540aae515d7d0153a97a767374fd9774ee2f2a8e279f737",
        ),
        (
            "series_management",
            "8560c1f4da610abcfa860975f808182fb9795f0a28a793971039169b72956fbc",
        ),
        (
            "shared_horizontal",
            "794c43adeab5f7bb509ba9866d424e28b08e841fcc5eada84bd2f00b6c9723d3",
        ),
        (
            "sheet_tabs",
            "798c1619ddb4194b005264ed5c068c526252d6d67b6f5071bfea664abada45f2",
        ),
    ] {
        extraction.verify_test(&format!("test_carbon_plot_{name}.py"), hash)?;
    }
    write_workbook(&extraction)?;
    if stage != "workbook" {
        write_layout(&extraction, stage == "all")?;
        println!("PASS: stage3d extraction {stage}");
    }
    Ok(())
}
