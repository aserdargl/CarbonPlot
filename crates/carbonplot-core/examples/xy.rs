use carbonplot_core::main_plot;
use serde_json::json;

fn main() -> carbonplot_core::Result<()> {
    let request = json!({
        "config": { "plot_type": 0, "title": "Displacement" },
        "entries": [{
            "id": "sensor-a", "name": "Sensor A", "kind": "series",
            "x": [0.0, 0.5, 1.0, 1.5],
            "y": [0.0, 1.0, 0.4, -0.2],
            "style": { "line_width": 2.0 }
        }]
    });
    let plot = main_plot::prepare(&request)?;
    println!("{plot:#}");
    Ok(())
}
