# CarbonPlot renderer

This Rust crate renders charts directly to PNG. It takes the original numeric columns, semantic chart settings and a TrueType/OpenType font. CarbonPlot plans bounds, ticks and layout. Rustybuzz shapes the text, Skrifa applies TrueType hinting, and the Rust rasterizer paints the glyphs, legend, data, axes and grid. The renderer accepts no pre-rendered layers and uses no SVG parser, Python or Qt.

The glyph coverage algorithm is based in part on the work of the FreeType Team. [FreeType license](https://github.com/freetype/freetype/blob/VER-2-13-3/docs/FTL.TXT)

The renderer also provides SVG and PDF vector export. Both formats contain geometry and glyph outlines. The Rust API accepts a nonzero-winding external path for raster and vector output.

On Windows, the `window` command opens the native XY viewer. Drag inside the plot to pan, scroll around the pointer to zoom, and double-click or press Home to restore the initial view. The window system menu exports the current view to SVG or PDF. Normal bounds and maximized state are stored under the user's local application data directory.

Ordered series are clipped only outside the visible viewport plus a stroke gutter. Each tile includes the adjacent source samples needed to preserve crossing segments. The raster uses fixed 64-pixel tiles regardless of worker count. Output tests cover a missing-data gap, coincident raster endpoints, viewport clipping and identical pixels at one, two and four workers.

The chart renderer shares CarbonPlot’s hairline and wide-stroke implementations and blends data coverage onto the existing chart background. Each source point in the clipped range is projected. `Chart::render_scaled` lays out in logical pixels and rasterizes at the requested device scale. The separate stroke probe retains its Zeno path.

## Layers, types and JSON

A chart is a list of layers, and a layer is a list of marks: lines, markers, polygons, segments, error bars, text, rules, spans and fields. `Chart::from_layers` places them on shared axes and draws them in every format.

```rust
use carbonplot_headless_2d::{layer::{Layer, Pen}, Chart, ChartOptions, SANS};

let line = Layer::line(vec![0., 1., 2.], vec![0., 1., 4.], Pen::new([37, 99, 235, 255], 2.));
let chart = Chart::from_layers([line.named("squares")], SANS, &ChartOptions::default())?;
let image = chart.render(None)?;
```

`types` has a function per chart type that returns layers and the axes they need. A type of your own is a function that returns a `types::Plot`, and needs no change here.

`spec` reads the same charts from JSON. Unknown settings are errors.

```json
{"title": "Waves", "theme": "dark", "x": {"scale": "log"}, "layers": [
  {"kind": "line", "x": [1, 10, 100], "y": [0, 2, 1], "name": "A", "dash": "dashed"},
  {"kind": "hline", "at": 1.5, "text": "limit"}
]}
```

```sh
cargo run -p carbonplot-headless-2d --example chart -- font.ttf chart.json chart.png 2
cargo run --release -p carbonplot-headless-2d --example speed
```

## Workspace API

Use `cargo test --locked -p carbonplot-headless-2d` from the root. The library provides these entry points alongside the linear CLI.

- `Chart::from_plot` borrows a typed result of any `PlotKind`, including filled boxes, violins and histograms. A series without its own `SeriesStyle` takes the next color of `carbonplot_core::main_plot::SERIES_COLORS`. The first series uses `ChartOptions::color`. Scales, error bars and category labels come from the request.
- `Chart::from_field` draws a `carbonplot_core::field::Field` as a heatmap or filled contours with a color bar.
- `Panels::new` places several charts on one page and writes PNG, SVG or PDF.
- `PreparedChart::scaled` transforms finite columns once. Choose `AxisScale::Linear`, `Log10` or `SymLog(threshold)` independently. Log inputs must be positive. Views and tick spacing use transformed coordinates. Labels show original units.
- `PreparedChart::outlines` accepts a single-series core request for modes 3 through 7. It draws geometry outlines, including error segments. Polygon fills, marker caps, outlier markers and categorical labels are omitted.

Call `.chart(font, &options)` on prepared data before PNG, SVG or PDF output. `encode_png` uses fast lossless compression. `encode_png_uncompressed` skips it when speed matters more than file size.

Run `cargo bench -p carbonplot-headless-2d` to measure rendering. Set `CARBONPLOT_FONT` if the default font is missing. The portable `viewport` module provides drag and wheel calculations for GUI hosts. The bundled native viewer uses Win32.

## Build and reproduce

From this directory, build both Rust executables and run the comparison. The benchmark generates the shared fixtures, schedules both renderers, and writes `paired.json`. It uses the Datenburg virtual environment to render the Qt reference. Set `DATENBURG_PYTHON` to use a different interpreter with the same dependencies.

```powershell
$scratch = 'C:/test/test_carbonplot/temp_test_x/carbonplot-headless-2d_x'
$env:CARGO_TARGET_DIR = Join-Path $scratch 'target_x'
cargo test --release --locked
cargo build --release --locked
$render = Join-Path $env:CARGO_TARGET_DIR 'release/carbonplot-render-2d.exe'
$compare = Join-Path $env:CARGO_TARGET_DIR 'release/compare_qt.exe'
$font = Join-Path $env:WINDIR 'Fonts/segoeui.ttf'
$out = Join-Path $scratch 'measurements_x'
& $compare 'D:/MySoftware/Datenburg' $render $font $out
```

Use the executable alone to render the generated sample data. A chart options file can contain an empty JSON object to use defaults.

```powershell
$inputs = "$out/1000000-data_x"
& $render render "$out/chart.json" "$inputs/x.f64" "$inputs/y.f64" $font "$out/standalone.png"
& $render svg "$out/chart.json" "$inputs/x.f64" "$inputs/y.f64" $font "$out/standalone.svg"
& $render pdf "$out/chart.json" "$inputs/x.f64" "$inputs/y.f64" $font "$out/standalone.pdf"
& $render window "$out/chart.json" "$inputs/x.f64" "$inputs/y.f64" $font
```

Chart settings can specify `width`, `height`, `dots_per_meter`, `title`, `x_label`, `y_label`, `legend`, `legend_position`, `bounds`, `color`, `background`, `line_width`, `antialias`, `grid` and `minor_grid`. Bounds are `[xmin, xmax, ymin, ymax]`. Omit them for data-driven limits. Colors are RGBA byte arrays. The data files are separate little-endian f64 columns. Nonfinite pairs break the line and source points stay in input order. Ordered X enables viewport clipping.

`legend_position` is `auto` by default and picks the corner or edge center that covers the least data. When every spot covers some, `outside_right` places the legend beside the plot. The other values are `top_right`, `top_left`, `bottom_right`, `bottom_left` and `hidden`. The native viewer keeps an automatic legend at the upper right so it does not move while panning.

For multiple series, pass a JSON manifest in place of the two column arguments. Column paths are relative to the manifest. Series render in manifest order and share automatic bounds. Each series may specify `legend`, `color` and `line_width`. The first series falls back to the chart color and later ones to the automatic palette. A missing width uses the chart setting.

Set `marker` to an object to draw markers with the line. Set `show_line` to `false` for a scatter series. A marker takes `shape` (`circle`, `square`, `diamond`, `triangle` or `pentagon`), `diameter` in logical pixels and an optional RGBA `outline` with `outline_width`. Provide these fields in the chart settings for the two-column command or on the corresponding entry in a series manifest. Markers match the series color and clip to the plot while legend samples stay visible.

```json
[
  {"x":"first-x.f64","y":"first-y.f64","legend":"Force","color":[37,99,235,255]},
  {"x":"second-x.f64","y":"second-y.f64","legend":"Reference","color":[220,38,38,255],"line_width":2.0}
]
```

```powershell
& $render render "$out/chart.json" "$out/series.json" $font "$out/multiple.png"
& $render svg "$out/chart.json" "$out/series.json" $font "$out/multiple.svg"
& $render pdf "$out/chart.json" "$out/series.json" $font "$out/multiple.pdf"
& $render window "$out/chart.json" "$out/series.json" $font
```

## Fully standalone benchmark

The reference is the current Datenburg Qt canvas. The candidate is a separate Rust process with a Windows system-only DLL search path. Both use the same original f64 columns, Segoe UI, 960 × 600 pixels, 96 DPI, matching automatic bounds and identical manual pan limits. The first-frame timer includes chart preparation and the finished frame. The PNG timer includes a full redraw and lossless uncompressed RGBA output. Data file loading and Rust process startup are outside the measured intervals. Qt's first-frame path also builds application state, including its point-selection index, so these are timings for the two complete measured paths.

| Samples | First frame Qt → Rust | Pan Qt → Rust | PNG Qt → Rust |
| ---: | ---: | ---: | ---: |
| 10,000 | 19.99 → 3.93 ms | 5.23 → 2.57 ms | 38.82 → 5.74 ms |
| 100,000 | 25.86 → 4.11 ms | 9.17 → 3.59 ms | 37.53 → 5.76 ms |
| 1,000,000 | 81.37 → 7.83 ms | 12.59 → 3.96 ms | 44.40 → 7.65 ms |

Each first-frame and PNG number is a median of nine runs following two warm-ups per arm. Each pan number is a median of 45 observations. The benchmark rotates arm order and verifies matching data hashes, bounds, PNG dimensions and output density. On the million-point dataset the whole-frame mean absolute RGBA error was 0.654 for the first frame and 0.526 for pan on the 0–255 scale. The directional blue-trace correspondence within one pixel was at least 99.9949% across the fixture pairs. Rasterization and font hinting account for residual pixel differences. Raw measurements and rendered output are in `C:/temp_test/carbonplot-standalone-chart-20261125/paired`.

## Earlier stroke-only benchmark

Windows, Intel Core i9-14900K, Qt 6.10.0 offscreen, CarbonPlot native 0.1.0. Both arms use the current Datenburg canvas, visible extent, source data, ticks, labels, legend and PNG workflow. The Rust arm replaces the data stroke and PNG encoder inside an isolated test process. This keeps layout and style costs in both arms. The standalone executable confirms the complete render can also run without Qt given a resolved layout.

The test uses identical f64 arrays, a 960 × 600 canvas and 96 DPI. A first-frame run begins with a fresh canvas and includes retaining source data and drawing. Each panning run changes the viewport five times. The PNG run resets to Auto, paints at export resolution, and writes the lossless RGBA file with no compression in both arms. The output files differ by 0.15% in size. Two warm-ups per arm/n are excluded. Each first-frame and PNG number is a median of nine runs, and each pan number is a median of 45 observations. Trial order alternates. Baseline module hashes were stable within the final run.

| Samples | First frame Qt → Rust | Pan Qt → Rust | PNG Qt → Rust |
| ---: | ---: | ---: | ---: |
| 10,000 | 22.90 → 24.06 ms | 7.08 → 6.84 ms | 42.52 → 32.24 ms |
| 100,000 | 46.59 → 42.63 ms | 18.97 → 20.43 ms | 45.85 → 60.51 ms |
| 1,000,000 | 128.89 → 92.95 ms | 20.88 → 24.30 ms | 85.44 → 77.72 ms |

The symmetric one-pixel correspondence of the blue stroke mask was at least 99.995% across all pairs. Whole-frame mean absolute RGBA error ranged from 0.185 to 1.005 on the 0–255 scale with no alpha mismatches. At one million samples the Rust image had about 10% more pixels above the blue-mask threshold in the first frame and 12% more during pan. The rasterizers therefore give measurably different edge coverage. The full Rust PNG, with SVG-rendered labels and grid, had a first-frame whole-image mean absolute error of 1.393 at one million points.

The current results cover one smooth synthetic single-series XY line with full source retention. The standalone path takes precomputed vector layout layers and has no automatic layout or interaction. The measured speed difference applies to the paired application path. Raw observations, image pairs and standalone fixtures are in `C:/test/test_carbonplot/test_assets/legacy_validation_archives/carbonplot_headless_2d_20261125/final`.

Zeno stroke and alpha-mask behavior is documented in the [Zeno rasterization API](https://docs.rs/zeno/0.3.3/zeno/).

## Direct coverage benchmark

The same benchmark ran the current Qt path, the earlier Zeno prototype, and the direct-coverage prototype in one process. All three used the original f64 input buffers, confirmed by matching their hashes against the initial run. There were two warm-ups per arm and sample count. The nine measured trials rotated execution order across the three arms. Each trial included five pans. The Qt baseline source hashes were stable during measurement.

| Samples | First frame Qt / earlier / direct | Pan Qt / earlier / direct | PNG Qt / earlier / direct |
| ---: | ---: | ---: | ---: |
| 10,000 | 38.11 / 37.82 / 35.94 ms | 7.63 / 8.26 / 6.38 ms | 71.65 / 60.24 / 57.44 ms |
| 100,000 | 54.48 / 43.28 / 38.53 ms | 19.73 / 19.02 / 9.09 ms | 87.26 / 64.01 / 59.11 ms |
| 1,000,000 | 124.86 / 90.66 / 73.59 ms | 17.81 / 21.11 / 9.45 ms | 81.52 / 73.17 / 61.53 ms |

At one million points the median pan was 55% shorter than the earlier prototype and 47% shorter than Qt. Pan p95 was 21.03 ms for Qt, 24.45 ms for the earlier prototype, and 10.33 ms for direct coverage. Whole-frame mean absolute RGBA error against Qt fell from 1.005 to 0.266 for the first frame, and from 0.798 to 0.222 during pan on the 0–255 scale. All blue stroke pixels in the tested image pairs had a counterpart within one pixel in both directions. At one million points the pan image had 2.0% fewer above-threshold blue pixels than Qt, compared with 12.4% more in the earlier prototype. Antialias coverage and compositing still produce pixel-level differences.

The standalone executable also generated the first and panned PNGs for all three dataset sizes. When the comparison includes the standalone SVG layers, the one-million-point pan's mean absolute RGBA difference from Qt fell from 1.102 to 0.526. Raw observations, source hashes and image pairs are in `C:/test/test_carbonplot/test_assets/legacy_validation_archives/carbonplot_headless_2d_20261125/hairline-final`.
