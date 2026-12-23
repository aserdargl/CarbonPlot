use carbonplot_core::{main_plot::*, science::linear_fit};
fn main() -> carbonplot_core::Result<()> {
    let series = SeriesEntry {
        id: "sensor",
        name: "Distance",
        x: &[0., 1., 2.],
        y: &[1., 3., 5.],
        ..Default::default()
    };
    let request = PlotRequest {
        config: PlotConfig::default(),
        entries: &[series],
    };
    println!(
        "bounds {:?}, fit {:?}",
        request.prepare()?.bounds,
        linear_fit(series)?
    );
    Ok(())
}
