# Changelog

The 0.x API can change between minor versions.

## Unreleased

### Added

- `PlotKind::Box`, `Violin`, `Histogram`, `MeanBar` and `MeanSd` in the borrowed API.
- `SeriesEntry::x_err`, `y_err` and `style`, `PlotConfig::scales` and `PlotConfig::missing`.
- `SERIES_COLORS`, a palette checked for color vision deficiency on a white background.
- `carbonplot_core::field` for heatmaps and contours from borrowed grids.
- Renderer: filled statistical charts, category labels, error bar caps, outliers, heatmaps, contours, color bars and multi-panel pages.
- `carbonplot`, a Python package that draws PNG, SVG and PDF files from arrays.
- Type stubs for `carbonplot` and `carbonplot_native`.
- A workflow that builds Windows and Linux wheels and attaches them to a published release.
- `ChartOptions::legend_position` and the Python `legend` argument, including a legend beside the plot.
- Criterion benchmarks, property tests and a test of the Qt stroke bridge against the installed Qt.

### Changed

- **Breaking:** `SeriesEntry` and `PlotConfig` have new fields. End literals with `..Default::default()`.
- **Breaking:** `PlotKind` and `SeriesGeometry` are non-exhaustive and have new variants.
- `Chart::from_plot` gives each series its own color. It drew every series in the chart color before.
- `Chart::from_plot` leaves a 4% margin around automatic bounds so markers, error bars and bar tops are not cut. Plain lines keep the exact data limits.
- The legend moves to the spot that covers the least data. Set `LegendPosition::TopRight` for the earlier behavior.
- `encode_png` compresses its output. Use `encode_png_uncompressed` for the earlier behavior.
- Source references moved from Rust comments to [PROVENANCE.md](docs/PROVENANCE.md).

## 0.2.0

- Added borrowed bar and scatter-with-fit charts.
- Fit, axis and contour tolerances follow the scale of the data.
- Typed errors for 3D scenes and unit conversion.
- Checks on the Qt stroke bridge inputs.

## 0.1.0

- First public release.
