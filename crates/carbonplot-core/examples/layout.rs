use carbonplot_core::layout::LayoutCore;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut layout = LayoutCore::new();
    layout.set_grid(2, 2)?;
    for _ in 0..3 {
        layout.add_panel()?;
    }
    println!("{:?} {:?}", layout.grid_shape(), layout.placements());
    Ok(())
}
