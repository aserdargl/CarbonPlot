#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const SCIENCE: &str = "3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe";

fn group_visibility(source: &str) -> String {
    const FIELDS: &[&str] = &[
        "col_index",
        "x_label",
        "x",
        "y",
        "raw_y",
        "share_pct",
        "name",
        "enabled",
        "points",
    ];
    let mut code = String::new();
    for line in source.split_inclusive('\n') {
        if [
            "fn parse_raw_series",
            "fn aggregate_replicates",
            "struct RawPoint",
            "struct RawSeries",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
        {
            code.push_str("pub(super) ");
            code.push_str(line);
        } else if let Some(field) = line.strip_prefix("    ").filter(|value| {
            value
                .split_once(':')
                .is_some_and(|(name, _)| FIELDS.contains(&name))
        }) {
            code.push_str("    pub(super) ");
            code.push_str(field);
        } else {
            code.push_str(line);
        }
    }
    code
}

fn main() -> io::Result<()> {
    let (extraction, stage) =
        Extraction::with_stage("extract_stage3c2", &["groups", "fits", "all"])?;
    let stage = stage.as_deref().unwrap_or("all");
    for (name, digest) in [
        (
            "test_carbon_plot_science.py",
            "1c76b399bb1ca45a6662c7140fafc870f80ca32508fbbbb8874f87b7b9f9c0f5",
        ),
        (
            "test_carbon_plot_all_types.py",
            "f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13",
        ),
    ] {
        extraction.verify_test(name, digest)?;
    }
    let part = |first, last| extraction.part("carbon_plot_science.rs", SCIENCE, first, last);
    let shared = part(13, 110)?.replace("crate::accurate_numeric", "crate::numeric");
    let groups = group_visibility(&part(111, 607)?);
    let fits = part(608, 1450)?
        .replace(
            "fn compute_series_fits(",
            "pub(super) fn compute_series_fits(",
        )
        .replace(
            "fn fit_arrhenius_series(\n",
            "pub(super) fn fit_arrhenius_series(\n    units: &dyn crate::units::UnitResolver,\n",
        )
        .replace(
            "pub(super) fn compute_series_fits(\n",
            "pub(super) fn compute_series_fits(\n    units: &dyn crate::units::UnitResolver,\n",
        )
        .replace(
            "fit_arrhenius_series(&xs,",
            "fit_arrhenius_series(units, &xs,",
        )
        .replace(
            "crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine(x_unit)",
            "units.temperature_affine(x_unit).map(|a| (a.scale(), a.offset()))",
        );
    let field = part(1451, 2289)?
        .replace(
            "fn compute_contour_scene(",
            "pub(super) fn compute_contour_scene(",
        )
        .replace(
            "fn compute_surface_3d_scene(",
            "pub(super) fn compute_surface_3d_scene(",
        );
    let entry = part(2290, 2374)?
        .replace("pub(crate) fn compute_science_plan(request: &Value) -> Result<Value, String>", "pub fn compute_science_plan(request: &Value, units: &dyn crate::units::UnitResolver) -> crate::Result<Value>")
        .replace("compute_series_fits(\n", "compute_series_fits(\n            units,\n");
    let tests = part(2375, 2575)?
        .replacen("use super::*;", r#"use super::*;
    use crate::science::test_units::ScienceTestUnits;
    fn compute_science_plan(request: &Value) -> crate::Result<Value> {
        super::compute_science_plan(request, &ScienceTestUnits)
    }
"#, 1)
        .replace("use super::*;\n\n    #[test]\n    fn arrhenius_rejects", "use super::*;\n    use crate::science::test_units::ScienceTestUnits;\n\n    #[test]\n    fn arrhenius_rejects")
        .replace("fit_arrhenius_series(", "fits::fit_arrhenius_series(&ScienceTestUnits, ");
    let mut header = String::from("//! Scientific plans; source arithmetic and JSON field order are preserved.\n#![allow(clippy::manual_range_contains)]\n");
    let mut modules = String::from("mod groups;\nuse groups::*;\n");
    if stage != "groups" {
        modules.push_str("mod fits;\nuse fits::*;\n");
    }
    if stage == "all" {
        modules.push_str("mod field;\nuse field::*;\n#[cfg(test)]\nmod test_units;\n");
    } else {
        header.push_str("#![allow(dead_code, unused_imports)]\n");
    }
    let mut module = format!("{header}{modules}{shared}");
    if stage == "all" {
        module.push_str(&entry);
        module.push_str(&tests);
    }
    extraction.output_without_children("crates/carbonplot-core/src/science/mod.rs", &module)?;
    extraction.output_without_children(
        "crates/carbonplot-core/src/science/groups.rs",
        &format!("use super::*;\n{groups}"),
    )?;
    if stage != "groups" {
        extraction.output_without_children("crates/carbonplot-core/src/science/fits.rs",
            &format!("// Preserve source loop/index arithmetic.\n#![allow(clippy::needless_range_loop)]\nuse super::*;\n{fits}"))?;
    }
    if stage == "all" {
        extraction.output_without_children("crates/carbonplot-core/src/science/field.rs",
            &format!("// Preserve source loop/index arithmetic and tuple schema.\n#![allow(clippy::needless_range_loop, clippy::type_complexity)]\nuse super::*;\n{field}"))?;
        let probe = include_str!("../../science_probe.rs.inc")
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n");
        extraction.output_without_children(
            "tools/equivalence/src/stage3c2_original.rs",
            &format!("#![allow(dead_code)]\n{}{probe}", part(13, 2374)?),
        )?;
        extraction.output_without_children(
            "tools/equivalence/src/stage3c2_production.rs",
            &format!("#![allow(dead_code)]\n{shared}{groups}{fits}{field}{entry}{probe}"),
        )?;
    }
    println!("PASS: stage3c2 extraction {stage}; pinned sources, explicit visibility/unit/API boundaries");
    Ok(())
}
