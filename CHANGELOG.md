# Changelog

The 0.x API can change between minor versions.

## 0.3.0

### Added

- Renderer: layers. A chart takes any number of `Layer`s made of lines, markers, polygons, segments, text and fields, and every output format draws them. `types` holds a function per chart type that returns layers, and new types need nothing else.
- More than 60 chart types: area, band, step, stem, stacked, waterfall, density, ECDF, Q-Q, strip, swarm, ridgeline, 2D histogram, hexbin, correlation, vector field, streamline, triangle mesh, spectrogram, polar, ternary, radar, Smith, Bode, Nyquist, wind rose, pie, treemap, sunburst, Sankey, network, dendrogram, Gantt, candlestick, gauge and 3D charts.
- Renderer: themes, dashes, marker shapes, a second Y axis, dates, inverted axes, custom ticks and formats, notes, insets, superscripts and subscripts, a built-in font and text in PDF files that can be selected.
- `spec`: a chart as JSON with optional binary columns, shared by Python, the browser and the command line.
- `carbonplot-web`: interactive charts in the browser with zoom, pan, turning, values under the pointer, linked axes and live data.
- Python: `Figure` with a method per chart type, columns by name from dicts and data frames, dates and names on axes, `extend`, `to_html`, `show`, `interactive`, `bode`, `joint` and `fit`.
- `science::curve_fit`.
- Wheels for macOS and ARM Linux, and limits on speed and size in CI.

- `PlotKind::Box`, `Violin`, `Histogram`, `MeanBar` and `MeanSd` in the borrowed API.
- `SeriesEntry::x_err`, `y_err` and `style`, `PlotConfig::scales` and `PlotConfig::missing`.
- `SERIES_COLORS`, a palette checked for color vision deficiency on a white background.
- `carbonplot_core::field` for heatmaps and contours from borrowed grids.
- Renderer: filled statistical charts, category labels, error bar caps, outliers, heatmaps, contours, color bars and multi-panel pages.
- `carbonplot`, a Python package that draws PNG, SVG and PDF files from arrays.
- Types for `carbonplot` and stubs for `carbonplot_native`.
- A workflow that builds Windows and Linux wheels and attaches them to a published release.
- `ChartOptions::legend_position` and the Python `legend` argument, including a legend beside the plot.
- Criterion benchmarks, property tests and a test of the Qt stroke bridge against the installed Qt.
- `axes::tick_labels`, `main_plot::scaled_histogram_bar`, `Field::contours_at` and `FieldStyle::Levels`.
- Python: `xlim`, `ylim`, the `symlog` scale, `colors`, contour `levels` as band edges, and `Figure.to_pdf`.

### Fixed

- Tick labels show enough digits. Ticks at 1.25 and 1.75 read 1.2 and 1.8, and 1000.1 to 1000.3 all read 1000.
- Python: `heatmap` and `contour` reject `x` and `y` that do not match the shape of `z`. A transposed pair passed before.
- Python: a statistical chart or fit on a log axis reports zero and negative values. It left them out of the result before.
- Python: `scatter_fit` reports data without two different x values. It drew no line before.
- Python: `Figure.save` replaces an existing file only after a complete write.
- Fit lines and histogram bins are spaced evenly along a logarithmic axis.
- `histogram_bar` returns NaN for a slice that does not hold two edges. It panicked before.
- Contours stop with an error before they need more than about 2 GB.

### Changed

- A million points draw in about 25 ms and a million samples of a line in about 20 ms. They took 1300 and 140 ms before.
- PNG files of charts have three channels in place of four.

- SVG and PDF files store a marker shape and a contour band outline once, and PDF streams are compressed.
- `FieldStyle` is no longer `Copy` or `Eq`.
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
