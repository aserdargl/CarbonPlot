#[path = "../extraction.rs"]
mod extraction;

use extraction::Extraction;
use std::io;

const PAINT: &str = "5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d";
const HEADER: &str = "#![forbid(unsafe_code)]\n#![allow(clippy::type_complexity, clippy::manual_is_multiple_of)]\nuse serde_json::Value;\n";
const WRAPPERS: &str = r#"/// Encode the core's complete clipped point sequence without changing vertices.
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:205-279
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn clipped_typed_path(points: &[Option<[f64;2]>], d:[f64;4], r:[f64;4], margin:f64)->Vec<u8> {
    typed_path(&clipped_points(points,d,r,margin),d,r)
}
/// Map core points, retaining Qt duplicate/move semantics in core path_elements.
pub fn encode_path(points: impl Iterator<Item=Option<[f64;2]>>,d:[f64;4],r:[f64;4])->Vec<u8> {
    let (elements,last_move)=path_elements(points,d,r);
    encode_elements(&elements,last_move)
}
/// Serialize neutral core elements and last move index as QDataStream bytes.
pub fn encode_elements(elements: &[(i32,[f64;2])],last_move:usize)->Vec<u8> {
"#;

fn main() -> io::Result<()> {
    let extraction = Extraction::from_args("extract_stage4b")?;
    for (relative, hash) in [
        (
            "rust/datenburg_accel/src/carbon_plot_layout.rs",
            "1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35",
        ),
        (
            "tests/test_carbon_plot_native_transport.py",
            "ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522",
        ),
        (
            "tests/test_carbon_plot_dense_markers.py",
            "72699941714c8c6b52b58f01f37b31a9b68fa0ec7e6ff4b8e539494fb654d659",
        ),
        (
            "tests/test_carbon_plot_render_parity.py",
            "50cd51d54081d9235f4e597f6cb993260d09eb5babf227547930ce4c3fdedef3",
        ),
        (
            "plot/plot_carbon_canvas.py",
            "243678c25fe73fbe22354c0a3f6261d34e123afd3bfde42fe2178a4797a7dc9e",
        ),
    ] {
        extraction.verify_datenburg_path(relative, hash)?;
    }
    let part = |first, last| extraction.part("carbon_plot_paint.rs", PAINT, first, last);
    let mut codec =
        format!("{HEADER}use carbonplot_core::paint::{{mapped, path_elements, clipped_points}};\n");
    codec.push_str(&part(82, 183)?.replace("pub(crate)", "pub"));
    codec.push_str(&part(190, 204)?.replace("pub(crate)", "pub"));
    codec.push_str(WRAPPERS);
    codec.push_str(&part(280, 292)?.replace("in &elements", "in elements"));
    extraction.output("crates/carbonplot-qt-codec/src/lib.rs", &codec)?;
    extraction.output(
        "tools/equivalence/src/stage4b_original.rs",
        &format!("{HEADER}{}", part(82, 292)?),
    )?;
    println!("PASS: stage4b source SHA-256 and codec/oracle extraction");
    Ok(())
}
