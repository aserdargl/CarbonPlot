#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const ANALYSIS: &str = "c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2";
const AXES: &str = "fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6";
const MAIN: &str = "46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf";
const UNITS: &str = "03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68";
const ORACLE: &str = "#![allow(dead_code)]\n";
const ANALYSIS_PROBE: &str = r#"
// Test harness only: observe raw values before JSON maps nonfinite to null.
pub fn raw_probe(input: &str) -> Vec<u64> {
    let req: AnalyzeRequest = serde_json::from_str(input).unwrap();
    let r = analyze_matrix(req);
    let mut v = r.x_positions;
    for s in r.series {
        for p in s.points { v.extend([p.x,p.y,p.raw_y,p.share_pct]); }
        for p in s.smooth_points { v.extend(p); }
        v.extend(s.min_y); v.extend(s.max_y); v.push(s.sum_y);
    }
    for rows in [r.heatmap.cells,r.heatmap.raw_cells] {
        for row in rows { for cell in row { v.extend(cell); } }
    }
    v.extend([r.heatmap.min,r.heatmap.max]);
    for value in [r.kpi.min,r.kpi.max,r.kpi.mean,r.kpi.min_positive] { v.extend(value); }
    v.into_iter().map(f64::to_bits).collect()
}
pub fn pchip_probe(x: &[f64], y: &[f64], n: usize) -> Vec<u64> {
    monotone_pchip_curve(x,y,n).into_iter().flatten().map(f64::to_bits).collect()
}
"#;
const MAIN_PROBE: &str = r#"
// Test harness only: private numerical geometry before serde conversion.
pub fn raw_probe(x: &[f64], y: &[f64]) -> Vec<u64> {
    let mut v = Vec::new();
    for zero in [false,true] { v.extend(padded(y,zero));v.extend(padded_y(y,zero)); }
    if !y.is_empty() { let (edges,counts)=histogram(y); v.extend(edges);v.extend(counts.into_iter().map(|v|v as f64)); }
    if let Some(points)=fit(x,y) { for p in points { v.extend(p.into_iter().flatten()); } }
    v.into_iter().map(f64::to_bits).collect()
}
"#;

fn analysis(extraction: &Extraction, parser: bool, oracle: bool) -> io::Result<String> {
    let part = |first, last| extraction.part("carbon_plot.rs", ANALYSIS, first, last);
    if parser {
        return Ok(
            part(1598, 1702)?.replace("fn parse_clipboard_text", "pub fn parse_clipboard_text")
        );
    }
    let mut code = if oracle {
        ORACLE
    } else {
        "#![allow(clippy::collapsible_if)]\n"
    }
    .to_owned();
    code.push_str(&part(3, 875)?);
    code.push_str(&part(876, 1702)?);
    code.push_str(&part(1703, 1720)?.replace("#[pyfunction]\n", "").replace(
        "PyResult<String>",
        if oracle {
            "Result<String, String>"
        } else {
            "crate::Result<String>"
        },
    ));
    code = code.replace(
        "PyValueError::new_err",
        if oracle {
            "String::from"
        } else {
            "crate::Error::Analysis"
        },
    );
    code.push_str(&part(1721, 1923)?);
    code = code.replace("pub(super) fn range_text", "pub fn range_text");
    if !oracle {
        code = code.replace("fn parse_clipboard_text", "pub fn parse_clipboard_text");
    }
    Ok(code)
}

fn axes(extraction: &Extraction, grid: bool, oracle: bool) -> io::Result<String> {
    let part = |first, last| extraction.part("carbon_plot_axes.rs", AXES, first, last);
    let mut code = part(1, 101)?;
    if grid {
        return Ok(code.replace("pub(crate)", "pub"));
    }
    for (first, last) in [(102, 663), (664, 927), (928, 1417)] {
        code.push_str(&part(first, last)?);
    }
    if oracle {
        return Ok(format!("{ORACLE}{code}"));
    }
    code = code.replace("pub(crate)", "pub")
        .replace("fn build_top_x_axis(\n", "fn build_top_x_axis(\n    units: &dyn crate::units::UnitResolver,\n")
        .replace("build_top_x_axis(\n            ", "build_top_x_axis(\n            units,\n            ")
        .replace("pub fn compute_axis_plan(request: &Value) -> Result<Value, String>",
                 "fn compute_axis_plan_impl(request: &Value, units: &dyn crate::units::UnitResolver) -> Result<Value, String>")
        .replace("crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine(x_unit)",
                 "units.temperature_affine(x_unit).map(|a| (a.scale(), a.offset()))")
        .replace("\"unit_error\": message,", "\"unit_error\": message.to_string(),")
        .replace("crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine(\"°C\")",
                 "units.temperature_affine(\"°C\").map(|a| (a.scale(), a.offset()))");
    code.push_str(r#"
/// Plan axes with the host's temperature catalog. Domain notes remain JSON.
pub fn compute_axis_plan(request: &Value, units: &dyn crate::units::UnitResolver) -> crate::Result<Value> {
    compute_axis_plan_impl(request, units).map_err(crate::Error::Axes)
}

#[cfg(test)]
use crate::test_units::TestUnits;
"#);
    code.push_str(
        &part(1418, 1633)?
            .replace(
                "compute_axis_plan(&req)",
                "compute_axis_plan(&req, &TestUnits)",
            )
            .replace("build_top_x_axis(", "build_top_x_axis(&TestUnits, "),
    );
    Ok(format!("#![allow(clippy::manual_range_contains)]\n{code}"))
}

fn main_plot(extraction: &Extraction, helpers: bool, oracle: bool) -> io::Result<String> {
    let part = |first, last| extraction.part("carbon_plot_main.rs", MAIN, first, last);
    let mut code = part(1, 223)?;
    if helpers {
        code.push_str(&part(228, 228)?);
    } else {
        for (first, last) in [(224, 533), (534, 765), (766, 954)] {
            code.push_str(&part(first, last)?);
        }
    }
    if oracle {
        return Ok(format!("{ORACLE}{code}"));
    }
    code = code
        .replace("crate::accurate_numeric", "crate::numeric")
        .replace("crate::plot_distribution", "crate::distribution")
        .replace(
            "geometry_json(&numeric, mode == 5, entries.len())?",
            "geometry_json(&numeric, mode == 5, entries.len()).map_err(|e| e.to_string())?",
        )
        .replace("pub(crate)", "pub");
    if !helpers {
        for name in ["prepare", "prepare_render", "rename_series"] {
            code = code.replace(&format!("pub fn {name}("), &format!("fn {name}_impl("));
        }
        code.push_str(r#"
pub fn prepare(request: &Value) -> crate::Result<Value> {
    prepare_impl(request).map_err(crate::Error::MainPlot)
}
pub fn prepare_render(request: &Value) -> crate::Result<(Value, MainPaths)> {
    prepare_render_impl(request).map_err(crate::Error::MainPlot)
}
pub fn rename_series(request: &mut Value, result: &mut Value, names: &[String]) -> crate::Result<()> {
    rename_series_impl(request, result, names).map_err(crate::Error::MainPlot)
}
"#);
    }
    Ok(code)
}

fn main() -> io::Result<()> {
    let stages = [
        "all", "parser", "analysis", "grid", "axes", "helpers", "main",
    ];
    let (extraction, stage) = Extraction::with_stage("extract_stage3b", &stages)?;
    let stage = stage.as_deref().unwrap_or("all");
    for (path, hash) in [
        (
            "test_carbon_plot_all_types.py",
            "f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13",
        ),
        (
            "test_carbon_plot_axes_scales.py",
            "1f6de7eb476f68f7724b6986cbba58c6297586dd6daba60928e94d1f4563812d",
        ),
    ] {
        extraction.verify_test(path, hash)?;
    }
    let analysis_code = analysis(&extraction, stage == "parser", false)?;
    let axes_code = axes(&extraction, stage == "grid", false)?;
    let main_code = main_plot(&extraction, stage == "helpers", false)?;
    if matches!(stage, "all" | "parser" | "analysis") {
        extraction.output("crates/carbonplot-core/src/analysis.rs", &analysis_code)?;
    }
    if matches!(stage, "all" | "grid" | "axes") {
        extraction.output("crates/carbonplot-core/src/axes.rs", &axes_code)?;
    }
    if matches!(stage, "all" | "helpers" | "main") {
        extraction.output("crates/carbonplot-core/src/main_plot.rs", &main_code)?;
    }
    if stage == "all" {
        for (name, content, probe) in [
            (
                "analysis",
                analysis(&extraction, false, true)?,
                ANALYSIS_PROBE,
            ),
            ("axes", axes(&extraction, false, true)?, ""),
            ("main", main_plot(&extraction, false, true)?, MAIN_PROBE),
        ] {
            extraction.output(
                &format!("tools/equivalence/src/stage3b_original_{name}.rs"),
                &(content + probe),
            )?;
        }
        for (name, content, probe) in [
            ("analysis", analysis_code, ANALYSIS_PROBE),
            ("main", main_code, MAIN_PROBE),
        ] {
            extraction.output(
                &format!("tools/equivalence/src/stage3b_production_{name}.rs"),
                &(content + probe),
            )?;
        }
        extraction.output(
            "tools/equivalence/src/stage3b_original_units.rs",
            &format!(
                "{ORACLE}{}",
                extraction.part("graphcalc_worksheet/units.rs", UNITS, 7, 773)?
            ),
        )?;
    }
    println!("PASS: stage3b extraction {stage}; hash-pinned source slices and explicit boundary adaptations");
    Ok(())
}
