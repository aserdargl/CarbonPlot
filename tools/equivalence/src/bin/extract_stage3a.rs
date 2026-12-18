#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const COORDINATES: &str = "2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe";
const LABELS: &str = "283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f";
const PICKING: &str = "b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d";
const NAVIGATION: &str = "a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72";
const NAVIGATION_TESTS: &str = "c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9";
const PAINT: &str = "5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d";

fn main() -> io::Result<()> {
    let extraction = Extraction::from_args("extract_stage3a")?;
    let part = |module, hash, start, end| {
        extraction.part(&format!("carbon_plot_{module}.rs"), hash, start, end)
    };

    for (module, hash, end) in [
        ("coordinates", COORDINATES, 142),
        ("labels", LABELS, 117),
        ("picking", PICKING, 159),
    ] {
        let body = part(module, hash, 1, end)?;
        extraction.output(
            &format!("tools/equivalence/src/stage3a_original_{module}.rs"),
            &body,
        )?;
        let mut core = body
            .replace("pub(crate)", "pub")
            .replace("super::carbon_plot_paint", "crate::paint");
        if module == "coordinates" {
            core = core.replace("Result<(), String>", "Result<(), crate::Error>");
            for message in [
                "Invalid CarbonPlot coordinate domain or viewport.",
                "Invalid CarbonPlot axis break.",
            ] {
                core = core.replace(
                    &format!("\"{message}\".into()"),
                    &format!("crate::Error::Coordinates(\"{message}\".into())"),
                );
            }
        }
        extraction.output(&format!("crates/carbonplot-core/src/{module}.rs"), &core)?;
    }

    let nav = part("navigation", NAVIGATION, 6, 23)?;
    let tests = part("navigation_tests", NAVIGATION_TESTS, 1, 40)?;
    let tests = format!("#[cfg(test)]\nmod tests {{\n{tests}}}\n");
    extraction.output(
        "tools/equivalence/src/stage3a_original_navigation.rs",
        &format!("use super::carbon_plot_coordinates::Projection;\n{nav}{tests}"),
    )?;
    let nav = nav.replace("pub(crate)", "pub").replace(
        "Result<Option<[f64; 4]>, String>",
        "Result<Option<[f64; 4]>, crate::Error>",
    );
    let wrapper = r#"// Pure replacement for the PyO3 wrapper at carbon_plot_navigation.rs:25-29.
pub fn carbon_plot_box_zoom(projection_json: &str, corners: [[f64; 2]; 2]) -> crate::Result<Option<[f64; 4]>> {
let projection = serde_json::from_str(projection_json).map_err(|e| crate::Error::Coordinates(format!("Invalid CarbonPlot projection: {e}")))?;
box_bounds(projection, corners)
}
"#;
    extraction.output(
        "crates/carbonplot-core/src/navigation.rs",
        &format!("use crate::coordinates::Projection;\n{nav}{wrapper}{tests}"),
    )?;

    let mut paint = String::from("use serde_json::Value;\n");
    paint.push_str(&part("paint", PAINT, 4, 30)?.replace("#[pyo3::pyfunction]\n", ""));
    paint.push_str(&part("paint", PAINT, 45, 80)?);
    paint.push_str(&part("paint", PAINT, 184, 189)?);
    paint.push_str(
        &part("paint", PAINT, 205, 252)?
            .replace("clipped_typed_path", "clipped_points")
            .replace(") -> Vec<u8>", ") -> Vec<Option<[f64; 2]>>")
            .replace(
                "return typed_path(points, d, r);",
                "return points.to_vec();",
            )
            .replace("encode_path(visible.into_iter(), d, r)", "visible"),
    );
    paint.push_str(
        &part("paint", PAINT, 253, 279)?
            .replace("fn encode_path(", "pub(crate) fn path_elements(")
            .replace(") -> Vec<u8>", ") -> (Vec<(i32, [f64; 2])>, usize)"),
    );
    paint.push_str("    (elements, last_move)\n}\n");
    paint.push_str(&part("paint", PAINT, 294, 445)?);
    let allow = "#![allow(clippy::type_complexity, clippy::too_many_arguments, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::identity_op, clippy::items_after_test_module)]\n";
    extraction.output(
        "tools/equivalence/src/stage3a_original_paint.rs",
        &format!(
            "{allow}{}",
            paint.replace("fn heatmap_colors(", "pub(crate) fn heatmap_colors(")
        ),
    )?;
    extraction.output(
        "crates/carbonplot-core/src/paint.rs",
        &format!(
            "{allow}{}",
            paint
                .replace("pub(crate)", "pub")
                .replace("fn heatmap_colors(", "pub fn heatmap_colors(")
        ),
    )?;
    println!("PASS: stage3a source hashes, extracted bodies, boundary substitutions and rustfmt");
    Ok(())
}
