# CarbonPlot

[Türkçe](README.tr.md) · [Latest release](https://github.com/aserdargl/CarbonPlot/releases/latest) · [MIT](LICENSE)

**CarbonPlot is a Rust library for scientific plotting.** Give it a set of measurements and a chart configuration. It prepares the axes, series geometry and data needed to inspect a point. An application can keep that state while a reader pans, zooms or switches between panels.

![Two oscillations with the same frequency and different decay rates, drawn by CarbonPlot](docs/oscillations.png)

The blue and orange curves start at the same displacement. After two seconds, the orange peaks are already below 0.2 mm. [Run the example](tools/headless_2d/examples/oscillations.rs) to reproduce this figure from two synthetic signals, each sampled at 1,201 points.

## Use the library in a Rust project

Start with a current stable Rust toolchain. The core runs without Python, Qt or a Datenburg installation. Version 0.2.0 is distributed through GitHub. In a Cargo project, add the tagged dependency and the JSON helper used in this example.

```sh
cargo add carbonplot-core --git https://github.com/aserdargl/CarbonPlot --tag v0.2.0
cargo add serde_json
```

Put this [example](crates/carbonplot-core/examples/xy.rs) in `src/main.rs` and run `cargo run`.

```rust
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
```

The printed JSON has `supported: true`. Look at `result.main_scene` for the Cartesian geometry, `result.analysis.series` for the source points and `result.recipe` for chart settings. Use a unique series ID even when display names match. To compare two sensors, add another entry with its own ID and paired X and Y arrays.

## Borrow numeric columns

Run `cargo run --locked -p carbonplot-core --example science`. The [typed example](crates/carbonplot-core/examples/science.rs) borrows X and Y slices for plotting and linear regression. Use `Chart::from_plot` in the renderer to draw the prepared data directly. Use `PlotRequest::snapshot` when you need JSON inspection records.

Version 0.2.0 covers line, scatter, line with markers, bar and scatter with fit. The development checkout adds box, violin, histogram and mean charts, per-series colors, error bars, logarithmic axes and optional gaps for missing values. The [changelog](CHANGELOG.md) lists what is not released yet.

See [architecture](ARCHITECTURE.md) for the optional unit catalog, NumPy path and migration notes. [Contributing](CONTRIBUTING.md) covers tests and examples.

## Choose the part you need

| Task | Entry point | What it provides |
|---|---|---|
| Prepare a chart | [main_plot](crates/carbonplot-core/src/main_plot.rs) | Scene preparation, bounds, marker styling and reframing |
| Build interactive views | [layout](crates/carbonplot-core/src/layout) and [navigation](crates/carbonplot-core/src/navigation.rs) | Retained series, panel grids, linked axes, box zoom and point picking |
| Inspect measurements | [science](crates/carbonplot-core/src/science) and [uncertainty](crates/carbonplot-core/src/uncertainty.rs) | Replicate statistics, confidence intervals, fit overlays and error bars |
| Grid heatmaps and contours | [field](crates/carbonplot-core/src/field.rs) | Cell edges, value range, filled bands and contour lines from borrowed arrays |
| Display fields and surfaces | [paint](crates/carbonplot-core/src/paint) and [Scene3D](crates/carbonplot-core/src/scene3d/api.rs) | Heatmap cells, contour geometry, camera changes, raster frames and depth-aware picking |
| Connect a spreadsheet | [workbook](crates/carbonplot-core/src/workbook) | Ranges, series bindings, sheet state and batch edits |

## Render a figure without a window

![Eight panels: lines with a gap, error bars on logarithmic axes, box, violin, mean with standard deviation, histogram, heatmap and contour](docs/gallery.png)

The separate [experimental 2D renderer](tools/headless_2d) draws XY, statistical, heatmap and contour charts directly from numeric columns and combines them on one page. The [gallery example](tools/headless_2d/examples/gallery.rs) produces the figure above. Supply a local TrueType font and an output directory. From the repository root run

```sh
cargo run --locked --manifest-path tools/headless_2d/Cargo.toml --example oscillations -- "/path/to/font.ttf" "./output"
```

Replace the font path with a real file, for example `C:/Windows/Fonts/arial.ttf` on Windows. The example writes `oscillations.png`, `oscillations.svg` and `oscillations.pdf`. Text in the vector files is stored as glyph outlines. The renderer covers a subset of the core's chart types.

## Draw from Python

The [carbonplot package](crates/carbonplot-plot) is in the development checkout and has no published wheel yet. With a Rust toolchain installed, build it from the repository root.

```sh
python -m pip install ./crates/carbonplot-plot
```

```python
import carbonplot as cp

cp.plot([0, 1, 2], [0, 1, 4], title="Squares").save("squares.png")
```

## Integration and testing

```sh
cargo run --locked -p carbonplot-core --example xy
cargo test --locked -p carbonplot-core -p carbonplot-qt-codec
cargo doc --locked -p carbonplot-core --no-deps
```

- [carbonplot-py](crates/carbonplot-py) exposes the native module `carbonplot_native` through PyO3 and NumPy. Building the full workspace requires a compatible Python environment. See the [Windows build script](scripts/build_py.ps1).
- [carbonplot-qt-codec](crates/carbonplot-qt-codec) handles Qt data interchange. The host application supplies the window and input events.
- [RustMath](https://github.com/aserdargl/RustMath) can sample mathematical expressions and prepare CarbonPlot requests. Check its pinned dependency when combining versions.
- The 0.x APIs can change. One Python comparison against the November 2026 Datenburg extension differs in fields such as `tight_bounds` and error messages. Check your serialized output before replacing an older integration.

## License

CarbonPlot is released under the [MIT License](LICENSE). The experimental renderer credits the FreeType Team for its glyph coverage algorithm. See the [renderer notes](tools/headless_2d/README.md) for attribution. Fonts are supplied by the caller.
