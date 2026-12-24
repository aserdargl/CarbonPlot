# CarbonPlot architecture

## Data flow

The core owns geometry, bounds, statistics and retained state. A host can pass a JSON request to `main_plot::prepare` for complete hit records or keep a `layout::LayoutCore` across interactions. `workbook` manages sheets and bindings. `scene3d` owns topology, projection and rasterization.

`main_plot::PlotRequest::prepare` validates borrowed slices and returns series geometry and bounds for XY, box, violin, histogram and mean charts. Nonfinite values are errors unless `PlotConfig::missing` is `MissingData::Gap`. Values outside a logarithmic axis follow the same setting. The caller retains the arrays for the lifetime of the result. Pass that result to `carbonplot_headless_2d::Chart::from_plot`. Materializing `snapshot()` allocates JSON arrays.

`science::linear_fit` shares the science plan’s regression kernel. It uses compensated sums in translated, scaled coordinates with linear time and constant scratch space. Bar charts retain a width per series and sort a temporary X column only for unordered input. ScatterFit retains a 100-point fit alongside the borrowed samples. Python exposes `CarbonPlotLayout().linear_fit(x, y)` for contiguous one-dimensional NumPy float64 arrays, returning slope, intercept, R² and RMSE in that order. The method holds the Python lock while borrowing both arrays.

`field::FieldRequest` does the same for row-major grids and returns cell edges, filled bands and contour lines.

## Charts

`tools/headless_2d` draws. Its parts build on each other, and each one works without those after it.

1. `layer` holds the marks and draws them on a raster or vector page.
2. `chart` adds axes, ticks, legends, color bars and themes around layers. `panels` puts charts on a page.
3. `types` turns data into layers, one function per chart type.
4. `spec` reads JSON with optional binary columns and calls `types`. The Python package and `carbonplot-web` only talk to this part.

From 2,000 markers of one style on, raster output copies pictures of the marker placed at steps of an eighth pixel. From 50,000 samples on, a line keeps the first, lowest, highest and last sample per pixel column. Set `ChartOptions::simplify` to false to draw every sample.

## Units and adapters

Enable `carbonplot-core` feature `unit-catalog` and pass `&carbonplot_core::units::CatalogUnits` to `science::compute_science_plan` for temperature aliases and Kelvin conversion. Empty labels follow the worksheet convention of Kelvin. Hosts can supply their own `UnitResolver`. The Python adapter enables the feature and keeps worksheet diagnostics. The [maintenance guide](docs/MAINTENANCE.tr.md) describes catalog synchronization.

The Qt codec handles binary formats. The standalone [renderer](tools/headless_2d/README.md) shares core geometry. Native window bindings stay outside the core.

## Migration notes

After 0.2.0, `SeriesEntry` and `PlotConfig` gained fields, so end literals with `..Default::default()`. `PlotKind` and `SeriesGeometry` are non-exhaustive and need a wildcard arm.

Match `Error::Input` for typed input codes, series, axis and zero-based index. A length mismatch reports the first unpaired index. New enum variants affect exhaustive matches. The implicit conversion from String was removed. Select a domain explicitly, for example `.map_err(Error::Analysis)`. Legacy domain errors still carry messages.

`Executor::new` and automatic pools keep the eight-worker cap. A host that owns a larger CPU budget can opt in with `Executor::with_worker_limit(12, 16)`. Rayon’s maximum still applies.
