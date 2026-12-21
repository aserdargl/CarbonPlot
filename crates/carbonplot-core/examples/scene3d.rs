use carbonplot_core::scene3d::Scene3D;
fn main() -> Result<(), carbonplot_core::Error> {
    let _surface = Scene3D::from_json(r#"{"mode":"surface","matrix":[[0,1,2],[1,2,1],[2,1,0]]}"#)?;
    println!("Created a 3 by 3 surface");
    Ok(())
}
