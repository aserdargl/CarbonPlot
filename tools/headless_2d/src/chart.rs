use super::{
    blend_pixel,
    chart_line::draw_chart_line,
    field::FieldLayer,
    premultiply, premultiply_with_opacity,
    text::{paint, Font, GlyphRun},
    vector::VectorPage,
    LineView, MarkerStyle,
};
use carbonplot_core::{
    axes::{main_grid_ticks, tick_labels},
    main_plot::{
        scaled_histogram_bar, series_color, AxisScale, PlotKind, PlotResult, SeriesGeometry,
    },
    paint::{
        hairline::RasterImage,
        mapped,
        polyline_outline::{
            polyline_outline, Cap as RasterCap, Join as RasterJoin, Stroke as RasterStroke,
        },
        wide_stroke::{raster_elements, raster_polyline},
    },
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Write};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

const FRAME: [u8; 4] = [24, 33, 47, 255];
const GRID: [u8; 4] = [0, 0, 0, 92];
const MINOR_GRID: [u8; 4] = [209, 213, 219, 41];
const LEGEND_BACKGROUND: [u8; 4] = [255, 255, 255, 245];
const LEGEND_BORDER: [u8; 4] = [100, 116, 139, 255];
const LEGEND_SAMPLE_LENGTH: f32 = 35.0;
const LEGEND_TEXT_GAP: f32 = 4.0;
const AXIS_TITLE_GAP: f32 = 2.0;
const LEGEND_TEXT: [u8; 4] = [17, 24, 39, 255];
const WHITE: [u8; 4] = [255; 4];
const ERROR_CAP: f64 = 3.5;
const COLORBAR_GAP: f32 = 12.0;
const COLORBAR_WIDTH: f32 = 13.0;

/// Styling and view inputs. All positions are laid out from these values and the data.
#[derive(Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ChartOptions {
    pub width: u32,
    pub height: u32,
    pub dots_per_meter: u32,
    pub title: String,
    pub x_label: String,
    pub y_label: String,
    pub legend: Option<String>,
    pub legend_position: LegendPosition,
    pub bounds: Option<[f64; 4]>,
    pub color: [u8; 4],
    pub background: [u8; 4],
    pub line_width: f32,
    pub show_line: bool,
    pub marker: Option<MarkerStyle>,
    pub antialias: bool,
    pub grid: bool,
    pub minor_grid: bool,
}

impl Default for ChartOptions {
    fn default() -> Self {
        Self {
            width: 960,
            height: 600,
            dots_per_meter: 3780,
            title: String::new(),
            x_label: "X".into(),
            y_label: "Y".into(),
            legend: Some("Series".into()),
            legend_position: LegendPosition::Auto,
            bounds: None,
            color: [37, 99, 235, 255],
            background: WHITE,
            line_width: 1.0,
            show_line: true,
            marker: None,
            antialias: true,
            grid: true,
            minor_grid: true,
        }
    }
}

/// One linear XY series retaining its original columns and presentation.
pub struct ChartSeries<'a> {
    pub x: &'a [f64],
    pub y: &'a [f64],
    pub legend: Option<String>,
    pub color: [u8; 4],
    pub line_width: f32,
    pub show_line: bool,
    pub marker: Option<MarkerStyle>,
}

struct RetainedSeries<'a> {
    data: ChartSeries<'a>,
    /// Columns on a nonlinear axis. The source columns are used otherwise.
    display: Option<[Vec<f64>; 2]>,
    errors: Vec<ErrorBar>,
    ordered: bool,
    has_samples: bool,
    marker_path: Option<Path>,
    geometry: SeriesGeometry,
}

impl RetainedSeries<'_> {
    fn columns(&self) -> [&[f64]; 2] {
        match &self.display {
            Some([x, y]) => [x, y],
            None => [self.data.x, self.data.y],
        }
    }
}

/// Extent of one error bar along `axis`, in display coordinates.
pub(crate) struct ErrorBar {
    pub center: [f64; 2],
    pub axis: usize,
    pub ends: [f64; 2],
}

/// One chart with a single coordinate system for all retained series.
pub struct Chart<'a> {
    series: Vec<RetainedSeries<'a>>,
    auto: [f64; 4],
    options: ChartOptions,
    font: Font<'a>,
    grid: Value,
    pub(crate) scales: [AxisScale; 2],
    categories: Option<Vec<String>>,
    pub(crate) field: Option<FieldLayer>,
}

impl<'a> Chart<'a> {
    /// Retain the typed core plot's columns and bounds without a JSON snapshot.
    ///
    /// Series styles win over `options`. Without a style, the first series uses
    /// `options.color` and later ones follow
    /// [`SERIES_COLORS`](carbonplot_core::main_plot::SERIES_COLORS). View and
    /// option bounds use transformed coordinates on nonlinear axes.
    pub fn from_plot(
        plot: &PlotResult<'a>,
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        let config = plot.request.config;
        let kind = config.kind;
        let scales = plot.scales();
        let categories = plot.categories();
        let mut settings = options.clone();
        settings.title = config.title.to_owned();
        let entries = plot.request.entries;
        let auto = padded_bounds(plot);
        let series = entries.iter().enumerate().map(|(index, e)| ChartSeries {
            x: if kind.is_summary() { &[] } else { e.x },
            y: if kind.is_summary() { &[] } else { e.y },
            legend: (categories.is_none() && !e.name.is_empty()).then(|| e.name.to_owned()),
            color: e.style.color.unwrap_or(if index == 0 {
                options.color
            } else {
                series_color(index)
            }),
            line_width: e.style.line_width.unwrap_or(options.line_width),
            show_line: matches!(kind, PlotKind::Line | PlotKind::LineMarkers),
            marker: matches!(
                kind,
                PlotKind::Scatter | PlotKind::LineMarkers | PlotKind::ScatterFit
            )
            .then(|| options.marker.unwrap_or_default()),
        });
        let mut chart = Self::assemble(series, Some(auto), font, &settings)?;
        for (i, (series, entry)) in chart.series.iter_mut().zip(entries).enumerate() {
            series.geometry = plot.geometry(i).clone();
            if kind.is_summary() {
                series.has_samples = !matches!(series.geometry, SeriesGeometry::Samples);
                continue;
            }
            series.errors = error_bars(entry, scales);
            if scales != [AxisScale::Linear; 2] {
                let display = |scale: AxisScale, values: &[f64]| {
                    let place = |&v: &f64| {
                        if scale.accepts(v) {
                            scale.transform(v)
                        } else {
                            f64::NAN
                        }
                    };
                    values.iter().map(place).collect::<Vec<_>>()
                };
                let columns = [display(scales[0], entry.x), display(scales[1], entry.y)];
                let (bounds, ordered) = source_bounds(&columns[0], &columns[1])?;
                series.ordered = ordered;
                series.has_samples = bounds.is_some();
                series.display = Some(columns);
                if let SeriesGeometry::Fit { x, y } = &mut series.geometry {
                    *x = display(scales[0], x);
                    *y = display(scales[1], y);
                }
            }
        }
        chart.scales = scales;
        chart.categories = categories.map(|names| names.into_iter().map(str::to_owned).collect());
        Ok(chart)
    }

    /// An empty frame over `auto` bounds, for layers that are not XY series.
    pub(crate) fn frame(
        auto: [f64; 4],
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        Self::assemble([], Some(auto), font, options)
    }

    pub fn new(
        x: &'a [f64],
        y: &'a [f64],
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        Self::from_series(
            [ChartSeries {
                x,
                y,
                legend: options.legend.clone(),
                color: options.color,
                line_width: options.line_width,
                show_line: options.show_line,
                marker: options.marker,
            }],
            font,
            options,
        )
    }

    pub fn from_series(
        series: impl IntoIterator<Item = ChartSeries<'a>>,
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        Self::assemble(series, None, font, options)
    }

    fn assemble(
        series: impl IntoIterator<Item = ChartSeries<'a>>,
        known: Option<[f64; 4]>,
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        if options.width < 160
            || options.height < 120
            || options.dots_per_meter == 0
            || u64::from(options.width) * u64::from(options.height) > 268_435_456
        {
            return Err("Invalid chart dimensions, density or line width");
        }
        let mut retained = Vec::new();
        let mut auto: Option<[f64; 4]> = None;
        for data in series {
            if !data.line_width.is_finite() || data.line_width <= 0.0 {
                return Err("Invalid chart dimensions, density or line width");
            }
            let (bounds, ordered) = source_bounds(data.x, data.y)?;
            let marker_path = data
                .marker
                .map(|style| style.path().ok_or("Invalid marker dimensions"))
                .transpose()?;
            if let Some(bounds) = bounds {
                auto = Some(match auto {
                    Some([x0, x1, y0, y1]) => [
                        x0.min(bounds[0]),
                        x1.max(bounds[1]),
                        y0.min(bounds[2]),
                        y1.max(bounds[3]),
                    ],
                    None => bounds,
                });
            }
            retained.push(RetainedSeries {
                data,
                ordered,
                has_samples: bounds.is_some(),
                marker_path,
                display: None,
                errors: Vec::new(),
                geometry: SeriesGeometry::Samples,
            });
        }
        let mut auto = known
            .or(auto)
            .ok_or("Chart needs at least one finite XY sample")?;
        for axis in auto.as_chunks_mut::<2>().0 {
            if axis[0] == axis[1] {
                let padding = axis[0].abs().max(1.0) * 0.05;
                axis[0] -= padding;
                axis[1] += padding;
            }
        }
        Ok(Self {
            series: retained,
            auto,
            options: options.clone(),
            font: Font::parse(font)?,
            scales: [AxisScale::Linear; 2],
            categories: None,
            field: None,
            grid: json!({"x_tick": 5, "x_grid_subdivisions": 2}),
        })
    }

    /// Effective bounds after an optional pan or a chart-level manual view.
    pub fn domain(&self, view: Option<[f64; 4]>) -> [f64; 4] {
        view.or(self.options.bounds).unwrap_or(self.auto)
    }

    pub fn render(&self, view: Option<[f64; 4]>) -> Result<Pixmap, &'static str> {
        self.render_scaled(view, 1.0)
    }

    /// Render into device pixels while retaining layout and pen widths in logical pixels.
    pub fn render_scaled(
        &self,
        view: Option<[f64; 4]>,
        scale: f32,
    ) -> Result<Pixmap, &'static str> {
        let options = &self.options;
        let width = (options.width as f32 * scale).ceil();
        let height = (options.height as f32 * scale).ceil();
        if !scale.is_finite()
            || scale <= 0.0
            || width > 32768.0
            || height > 32768.0
            || f64::from(width) * f64::from(height) > 268_435_456.0
        {
            return Err("Invalid device scale or output dimensions");
        }
        let mut target = FrameTarget::Raster(
            Pixmap::new(width as u32, height as u32).ok_or("Invalid output dimensions")?,
        );
        self.paint_frame(&mut target, view, scale)?;
        let FrameTarget::Raster(image) = target else {
            unreachable!()
        };
        Ok(image)
    }

    /// Apply one external nonzero-winding clip to the completed chart.
    pub fn render_clipped(
        &self,
        view: Option<[f64; 4]>,
        scale: f32,
        clip: &Path,
    ) -> Result<Pixmap, &'static str> {
        let mut image = self.render_scaled(view, scale)?;
        let mut mask =
            tiny_skia::Mask::new(image.width(), image.height()).ok_or("Invalid clip dimensions")?;
        mask.fill_path(
            clip,
            FillRule::Winding,
            self.options.antialias,
            Transform::from_scale(scale, scale),
        );
        image.apply_mask(&mask);
        Ok(image)
    }

    /// Export the chart geometry and glyph outlines as SVG vectors.
    pub fn write_svg(
        &self,
        output: &mut impl Write,
        view: Option<[f64; 4]>,
        clip: Option<&Path>,
    ) -> io::Result<()> {
        self.vector_page(view)?.write_svg(output, clip)
    }

    /// Export a one-page PDF containing vector paths.
    pub fn write_pdf(
        &self,
        output: &mut impl Write,
        view: Option<[f64; 4]>,
        clip: Option<&Path>,
    ) -> io::Result<()> {
        self.vector_page(view)?.write_pdf(output, clip)
    }

    pub(crate) fn dots_per_meter(&self) -> u32 {
        self.options.dots_per_meter
    }

    pub(crate) fn vector_page(&self, view: Option<[f64; 4]>) -> io::Result<VectorPage> {
        let mut target = FrameTarget::Vector(VectorPage::new(
            [self.options.width, self.options.height],
            self.options.dots_per_meter,
        ));
        self.paint_frame(&mut target, view, 1.0)
            .map_err(io::Error::other)?;
        let FrameTarget::Vector(page) = target else {
            unreachable!()
        };
        Ok(page)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), &'static str> {
        if width < 160 || height < 120 || u64::from(width) * u64::from(height) > 268_435_456 {
            return Err("Invalid chart dimensions");
        }
        self.options.width = width;
        self.options.height = height;
        Ok(())
    }

    pub fn plot_bounds(&self, view: Option<[f64; 4]>) -> Result<[f64; 4], &'static str> {
        let (plot, _) = self.layout(self.domain(view))?;
        Ok(rect_bounds(plot))
    }

    /// Major and minor tick positions of one axis in display coordinates.
    fn ticks(&self, axis: usize, domain: [f64; 4], size: [f64; 2]) -> (Vec<f64>, Vec<f64>) {
        let [low, high] = [domain[2 * axis], domain[2 * axis + 1]];
        if let Some(names) = self.categories.as_ref().filter(|_| axis == 0) {
            let inside = |index: &f64| (low..=high).contains(index);
            let major = (0..names.len()).map(|index| index as f64).filter(inside);
            return (major.collect(), Vec::new());
        }
        let ticks = match self.scales[axis] {
            AxisScale::Linear => None,
            AxisScale::Log10 => decade_ticks(low, high, size[axis]),
            AxisScale::SymLog(threshold) => symlog_ticks(threshold, low, high, size[axis]),
        };
        if let Some(ticks) = ticks {
            return ticks;
        }
        let name = ["x", "y"][axis];
        main_grid_ticks(&self.grid, name, low, high, size[0], size[1])
    }

    fn tick_runs(
        &self,
        axis: usize,
        ticks: &[f64],
        pixels: f32,
        category_width: f32,
    ) -> Vec<GlyphRun> {
        let names = self.categories.as_ref().filter(|_| axis == 0);
        let labels: Vec<_> = match (names, self.scales[axis]) {
            (Some(names), _) => ticks
                .iter()
                .map(|&value| {
                    let name = names.get(value as usize).map_or("", String::as_str);
                    self.ellipsize(name, pixels, category_width)
                })
                .collect(),
            (None, AxisScale::Linear) => tick_labels(ticks),
            (None, scale) => ticks.iter().map(|&v| scale.label(v)).collect(),
        };
        labels
            .iter()
            .map(|text| self.font.run(text, pixels))
            .collect()
    }

    /// Shorten `name` with an ellipsis until it fits in `width` pixels.
    fn ellipsize(&self, name: &str, pixels: f32, width: f32) -> String {
        if self.font.run(name, pixels).width() <= width {
            return name.to_owned();
        }
        let mut display = String::from('…');
        let mut prefix_length = 0;
        for character in name.chars() {
            display.insert(prefix_length, character);
            if self.font.run(&display, pixels).width() > width {
                display.remove(prefix_length);
                break;
            }
            prefix_length += character.len_utf8();
        }
        display
    }

    fn layout(&self, domain: [f64; 4]) -> Result<(Rect, [f32; 4]), &'static str> {
        let options = &self.options;
        let pixels_per_point = (f64::from(options.dots_per_meter) * 0.0254).round() as f32 / 72.0;
        let tick_size = (8.0 * pixels_per_point).round().max(1.0);
        let label_size = (10.0 * pixels_per_point).round().max(1.0);
        let tick_height = self.font.height(tick_size);
        let label_height = self.font.height(label_size);
        let top = if options.title.is_empty() {
            18.0
        } else {
            36.0_f32.max(label_height + 15.0)
        };
        let bottom = (tick_height + label_height + 23.0 + AXIS_TITLE_GAP).max(52.0);
        let width = options.width as f32;
        let height = options.height as f32;
        let (y_ticks, _) = self.ticks(
            1,
            domain,
            [width - 90.0, height - top - bottom].map(f64::from),
        );
        let tick_width = self
            .tick_runs(1, &y_ticks, tick_size, 0.0)
            .iter()
            .map(GlyphRun::width)
            .fold(0.0_f32, f32::max);
        let left = (label_height + tick_width + 28.0 + AXIS_TITLE_GAP).max(68.0);
        let beside = if options.legend_position == LegendPosition::OutsideRight {
            let rows = self.legend_rows(label_size);
            22.0 + self
                .legend_size(&rows, label_size, width * 0.4)
                .map_or(0.0, |[legend, _]| legend)
        } else {
            22.0
        };
        let right = self.field.as_ref().map_or(beside, |field| {
            let ticks = self.colorbar_ticks(field, height - top - bottom);
            let labels = tick_labels(&ticks).into_iter();
            let labels = labels.map(|text| self.font.run(&text, tick_size).width());
            COLORBAR_GAP + COLORBAR_WIDTH + 14.0 + labels.fold(0.0_f32, f32::max)
        });
        let plot = Rect::from_ltrb(left, top, width - right, height - bottom)
            .ok_or("Chart is too small for axis labels")?;
        Ok((plot, [tick_size, label_size, tick_height, label_height]))
    }

    fn paint_frame(
        &self,
        target: &mut FrameTarget,
        view: Option<[f64; 4]>,
        scale: f32,
    ) -> Result<(), &'static str> {
        let options = &self.options;
        let domain = self.domain(view);
        if !domain.iter().all(|v| v.is_finite())
            || !(domain[1] - domain[0]).is_finite()
            || !(domain[3] - domain[2]).is_finite()
            || domain[0] >= domain[1]
            || domain[2] >= domain[3]
        {
            return Err("Expected finite, increasing axis bounds");
        }
        let (plot, [tick_size, label_size, tick_height, label_height]) = self.layout(domain)?;
        let geometry = rect_bounds(plot);
        let [width, height] = [options.width as f32, options.height as f32];
        let position = |x, y| mapped(x, y, domain, geometry);

        match target {
            FrameTarget::Raster(image) => {
                let [r, g, b, a] = options.background;
                image.fill(Color::from_rgba8(r, g, b, a));
            }
            FrameTarget::Vector(page) => {
                let rect =
                    Rect::from_xywh(0.0, 0.0, width, height).ok_or("Invalid page dimensions")?;
                page.fill(PathBuilder::from_rect(rect), options.background);
            }
        }
        let tick_baseline = self.font.baseline_offset(tick_size);
        let label_baseline = self.font.baseline_offset(label_size);
        let tick_box = (tick_height + 2.0).max(20.0);
        let device_transform = Transform::from_scale(scale, scale);

        if !options.title.is_empty() {
            let run = self.font.run(&options.title, label_size);
            target.text(
                &self.font,
                &run,
                [
                    plot.left() + (plot.width() - run.width()) * 0.5,
                    18.0 + label_baseline,
                ]
                .map(f64::from),
                FRAME,
                device_transform,
            );
        }

        let size = [geometry[2], geometry[3]];
        let category_width = self.categories.as_ref().map_or(0.0, |_| {
            (geometry[2] / (domain[1] - domain[0])) as f32 - 6.0
        });
        for axis in [1, 0] {
            let (major, _) = self.ticks(axis, domain, size);
            let vertical = axis == 0;
            let labels = self.tick_runs(axis, &major, tick_size, category_width);
            for (value, run) in major.into_iter().zip(labels) {
                let [x, y] = if vertical {
                    position(value, domain[2])
                } else {
                    position(domain[0], value)
                };
                if options.grid && !(vertical && self.categories.is_some()) {
                    let (from, to) = grid_segment(plot, if vertical { x } else { y }, vertical);
                    target.stroke(
                        &[from[0], from[1], to[0], to[1]],
                        GRID,
                        1.0,
                        scale,
                        Some(&[4.0, 2.0]),
                        None,
                        options.antialias,
                    )?;
                }
                let (from, to) = if vertical {
                    ([x, y], [x, y + 4.0])
                } else {
                    ([x - 4.0, y], [x, y])
                };
                target.stroke(
                    &[from[0], from[1], to[0], to[1]],
                    FRAME,
                    1.0,
                    scale,
                    None,
                    None,
                    options.antialias,
                )?;
                let text = if vertical {
                    [
                        x - f64::from(run.width()) * 0.5,
                        y + 5.0 + f64::from(tick_box) * 0.5 + f64::from(tick_baseline),
                    ]
                } else {
                    [
                        x - 6.0 - f64::from(run.width()),
                        y + f64::from(tick_baseline),
                    ]
                };
                target.text(&self.font, &run, text, FRAME, device_transform);
            }
        }

        if options.grid && options.minor_grid {
            for axis in [0, 1] {
                let (_, minor) = self.ticks(axis, domain, size);
                let vertical = axis == 0;
                for value in minor {
                    let [x, y] = if vertical {
                        position(value, domain[2])
                    } else {
                        position(domain[0], value)
                    };
                    let (from, to) = grid_segment(plot, if vertical { x } else { y }, vertical);
                    target.stroke(
                        &[from[0], from[1], to[0], to[1]],
                        MINOR_GRID,
                        0.6,
                        scale,
                        Some(&[1.0, 2.0]),
                        Some(plot),
                        options.antialias,
                    )?;
                }
            }
        }

        if let Some(field) = &self.field {
            field.paint(target, plot, domain, scale, options.antialias)?;
        }

        // Transformed zero is one on a logarithmic axis.
        if self.field.is_none()
            && self.scales[1] != AxisScale::Log10
            && domain[2] < 0.0
            && domain[3] > 0.0
        {
            let [_, y] = position(domain[0], 0.0);
            target.stroke(
                &[f64::from(plot.left()), y, f64::from(plot.right()), y],
                FRAME,
                0.9,
                scale,
                None,
                None,
                options.antialias,
            )?;
        }

        for series in self.series.iter().filter(|series| series.has_samples) {
            let [xs, ys] = series.columns();
            let color = series.data.color;
            let place = |x: f64, y: f64| self.place(x, y, domain, geometry);
            let bar = |target: &mut FrameTarget, sides: [f64; 2], y: f64, opacity: f32| {
                if let Some(rect) = self.bar_rect(sides, y, domain, geometry) {
                    target.bar(rect, color, opacity, scale, options.antialias);
                }
            };
            let line = match &series.geometry {
                SeriesGeometry::Bar { width } => {
                    for (&x, &y) in series.data.x.iter().zip(series.data.y) {
                        if self.scales[0].accepts(x) && self.scales[1].accepts(y) {
                            bar(target, [x - width / 2., x + width / 2.], y, 0.8);
                        }
                    }
                    None
                }
                SeriesGeometry::Histogram { edges, counts } => {
                    // Overlapping distributions stay readable when translucent.
                    let opacity = if self.series.len() > 1 { 0.5 } else { 0.8 };
                    for (edge, &count) in edges.windows(2).zip(counts) {
                        if count > 0 {
                            let sides = scaled_histogram_bar(edge, self.scales[0]);
                            bar(target, sides, count as f64, opacity);
                        }
                    }
                    None
                }
                SeriesGeometry::Mean {
                    position,
                    width,
                    mean,
                    deviation,
                } => {
                    let sides = [position - width / 2., position + width / 2.];
                    bar(target, sides, *mean, 0.8);
                    if let Some(sd) = deviation {
                        let display = |v| self.scales[1].transform(v);
                        let error = ErrorBar {
                            center: [*position, display(*mean)],
                            axis: 1,
                            ends: [display(mean - sd), display(mean + sd)],
                        };
                        target.error_bars(&[error], domain, plot, FRAME, 1.2, scale, options)?;
                    }
                    None
                }
                SeriesGeometry::Distribution {
                    outline,
                    segments,
                    position,
                    outliers,
                } => {
                    let ring: Vec<_> = outline.iter().map(|&[x, y]| place(x, y)).collect();
                    let [r, g, b, a] = color;
                    let alpha = (f32::from(a) * 0.5).round() as u8;
                    if let Some(path) = polygon_path(&ring) {
                        target.fill(&path, [r, g, b, alpha], plot, scale, options.antialias);
                    }
                    let width = f64::from(series.data.line_width).max(1.2);
                    let ring: Vec<_> = ring.into_iter().flatten().collect();
                    let clip = Some(plot);
                    if ring.len() >= 4 {
                        target.stroke(&ring, color, width, scale, None, clip, options.antialias)?;
                    }
                    for &[from, to] in segments {
                        let [from, to] = [from, to].map(|[x, y]| place(x, y));
                        // The rasterizer expects increasing coordinates.
                        let line = [
                            from[0].min(to[0]),
                            from[1].min(to[1]),
                            from[0].max(to[0]),
                            from[1].max(to[1]),
                        ];
                        target.stroke(&line, color, width, scale, None, clip, options.antialias)?;
                    }
                    let marker = MarkerStyle {
                        diameter: 6.0,
                        ..options.marker.unwrap_or_default()
                    };
                    let path = marker.path().ok_or("Invalid marker dimensions")?;
                    target.markers(
                        outliers
                            .iter()
                            .map(|&y| place(*position, y).map(|v| v as f32)),
                        &path,
                        marker,
                        color,
                        clip,
                        scale,
                        options.antialias,
                    )?;
                    None
                }
                SeriesGeometry::Fit { x, y } if x.len() >= 2 => {
                    Some((x.as_slice(), y.as_slice(), x.iter().all(|v| v.is_finite())))
                }
                _ if series.data.show_line => Some((xs, ys, series.ordered)),
                _ => None,
            };
            // A bar keeps its error marks visible in the frame color.
            let error_color = match series.geometry {
                SeriesGeometry::Bar { .. } => FRAME,
                _ => color,
            };
            let error_width = f64::from(series.data.line_width).max(1.2);
            target.error_bars(
                &series.errors,
                domain,
                plot,
                error_color,
                error_width,
                scale,
                options,
            )?;
            if let Some((line_x, line_y, ordered)) = line {
                target.data_line(
                    line_x,
                    line_y,
                    LineView {
                        domain,
                        plot: geometry,
                        clip: [
                            geometry[0] - 1.0,
                            geometry[1] - 1.0,
                            geometry[2] + 2.0,
                            geometry[3] + 2.0,
                        ],
                        color: series.data.color,
                        width: series.data.line_width,
                        miter_limit: 2.0,
                        antialias: u8::from(options.antialias),
                    },
                    ordered,
                    f64::from(scale),
                )?;
            }
            if let (Some(marker), Some(path)) = (series.data.marker, &series.marker_path) {
                let points = xs.iter().zip(ys).filter_map(|(&x, &y)| {
                    if !x.is_finite() || !y.is_finite() {
                        return None;
                    }
                    let [px, py] = position(x, y).map(|value| value as f32);
                    (px.is_finite() && py.is_finite()).then_some([px, py])
                });
                target.markers(
                    points,
                    path,
                    marker,
                    series.data.color,
                    Some(plot),
                    scale,
                    options.antialias,
                )?;
            }
        }
        target.stroke(
            &[
                plot.left(),
                plot.top(),
                plot.right(),
                plot.top(),
                plot.right(),
                plot.bottom(),
                plot.left(),
                plot.bottom(),
                plot.left(),
                plot.top(),
            ]
            .map(f64::from),
            FRAME,
            1.0,
            scale,
            None,
            None,
            options.antialias,
        )?;
        if let Some(field) = &self.field {
            self.draw_colorbar(target, field, plot, tick_size, scale)?;
        }

        let x_title = self.font.run(&options.x_label, label_size);
        target.text(
            &self.font,
            &x_title,
            [
                plot.left() + (plot.width() - x_title.width()) * 0.5,
                plot.bottom()
                    + tick_box
                    + 8.0
                    + AXIS_TITLE_GAP
                    + ((label_height + 2.0).max(22.0) * 0.5)
                    + label_baseline,
            ]
            .map(f64::from),
            FRAME,
            device_transform,
        );
        let y_title = self.font.run(&options.y_label, label_size);
        target.text(
            &self.font,
            &y_title,
            [-y_title.width() * 0.5, label_baseline].map(f64::from),
            FRAME,
            Transform::from_row(
                0.0,
                -1.0,
                1.0,
                0.0,
                ((label_height + 2.0) * 0.5 + 4.0).max(15.0),
                plot.top() + plot.height() * 0.5,
            )
            .post_scale(scale, scale),
        );
        self.draw_legend(target, plot, domain, label_size, device_transform)?;
        Ok(())
    }

    fn colorbar_ticks(&self, field: &FieldLayer, height: f32) -> Vec<f64> {
        let [low, high] = field.limits();
        let height = f64::from(height.max(1.0));
        let (ticks, _) = main_grid_ticks(&self.grid, "y", low, high, height, height);
        ticks
    }

    fn draw_colorbar(
        &self,
        target: &mut FrameTarget,
        field: &FieldLayer,
        plot: Rect,
        tick_size: f32,
        scale: f32,
    ) -> Result<(), &'static str> {
        let left = plot.right() + COLORBAR_GAP;
        let bar = Rect::from_xywh(left, plot.top(), COLORBAR_WIDTH, plot.height())
            .ok_or("Chart is too small for a color bar")?;
        field.paint_colorbar(target, bar, scale);
        let [low, high] = field.limits();
        let baseline = self.font.baseline_offset(tick_size);
        let ticks = self.colorbar_ticks(field, plot.height());
        for (&value, label) in ticks.iter().zip(tick_labels(&ticks)) {
            let fraction = ((value - low) / (high - low)) as f32;
            let y = f64::from(bar.bottom() - fraction * bar.height());
            let right = f64::from(bar.right());
            target.stroke(
                &[right, y, right + 4.0, y],
                FRAME,
                1.0,
                scale,
                None,
                None,
                self.options.antialias,
            )?;
            let run = self.font.run(&label, tick_size);
            target.text(
                &self.font,
                &run,
                [right + 7.0, y + f64::from(baseline)],
                FRAME,
                Transform::from_scale(scale, scale),
            );
        }
        let [l, t, r, b] = [bar.left(), bar.top(), bar.right(), bar.bottom()].map(f64::from);
        target.stroke(
            &[l, t, r, t, r, b, l, b, l, t],
            FRAME,
            1.0,
            scale,
            None,
            None,
            self.options.antialias,
        )
    }

    /// Raw data to pixels. Values below a logarithmic axis reach its edge.
    fn place(&self, x: f64, y: f64, domain: [f64; 4], geometry: [f64; 4]) -> [f64; 2] {
        let floor = |v: f64, low: f64| if v == f64::NEG_INFINITY { low } else { v };
        let x = floor(self.scales[0].transform(x), domain[0]);
        let y = floor(self.scales[1].transform(y), domain[2]);
        mapped(x, y, domain, geometry)
    }

    /// The part of a bar from zero to `y` that lies inside the plot.
    fn bar_rect(
        &self,
        [x0, x1]: [f64; 2],
        y: f64,
        domain: [f64; 4],
        geometry: [f64; 4],
    ) -> Option<Rect> {
        let [left, zero] = self.place(x0, 0., domain, geometry);
        let [right, top] = self.place(x1, y, domain, geometry);
        let [l, t, w, h] = geometry.map(|v| v as f32);
        Rect::from_ltrb(
            (left as f32).max(l),
            (top.min(zero) as f32).max(t),
            (right as f32).min(l + w),
            (top.max(zero) as f32).min(t + h),
        )
    }

    /// Name, text width and series of each legend row.
    fn legend_rows(&self, pixels: f32) -> Vec<(&str, f32, &RetainedSeries<'a>)> {
        if self.options.legend_position == LegendPosition::Hidden {
            return Vec::new();
        }
        let named = self.series.iter().filter_map(|series| {
            let name = series.data.legend.as_deref()?;
            (!name.is_empty()).then(|| (name, self.font.run(name, pixels).width(), series))
        });
        named.collect()
    }

    /// Frame width, at most `limit`, and row height.
    fn legend_size(
        &self,
        rows: &[(&str, f32, &RetainedSeries<'a>)],
        pixels: f32,
        limit: f32,
    ) -> Option<[f32; 2]> {
        let label_width = rows.iter().map(|row| row.1).reduce(f32::max)?;
        let width = (LEGEND_SAMPLE_LENGTH + LEGEND_TEXT_GAP + label_width + 24.0)
            .min(limit)
            .max(1.0);
        let marker_height = rows
            .iter()
            .filter_map(|(_, _, series)| {
                let path = series.marker_path.as_ref()?;
                let marker = series.data.marker?;
                Some(path.bounds().height() + 2.0 * marker.outline_margin())
            })
            .fold(0.0_f32, f32::max);
        let row = self.font.height(pixels).max(12.0).max(marker_height) + 5.0;
        Some([width, row])
    }

    fn draw_legend(
        &self,
        target: &mut FrameTarget,
        plot: Rect,
        domain: [f64; 4],
        pixels: f32,
        device_transform: Transform,
    ) -> Result<(), &'static str> {
        let rows = self.legend_rows(pixels);
        let limit = if self.options.legend_position == LegendPosition::OutsideRight {
            self.options.width as f32 * 0.4
        } else {
            plot.width() - 10.0
        };
        let Some([width, row]) = self.legend_size(&rows, pixels, limit) else {
            return Ok(());
        };
        let height = row * rows.len() as f32 + 8.0;
        let [x, y] = self.legend_origin(plot, domain, [width, height]);
        let scale = f64::from(device_transform.sx);
        match target {
            FrameTarget::Raster(image) => {
                if width <= 2.0 {
                    let path = rounded_rect(x, y, width, height);
                    image.fill_path(
                        &path,
                        &paint(LEGEND_BACKGROUND),
                        FillRule::Winding,
                        device_transform,
                        None,
                    );
                    let outline = Stroke {
                        width: 1.0,
                        line_cap: LineCap::Square,
                        ..Stroke::default()
                    };
                    image.stroke_path(
                        &path,
                        &paint(LEGEND_BORDER),
                        &outline,
                        device_transform,
                        None,
                    );
                } else {
                    raster_legend_frame(image, [x, y, width, height].map(f64::from), scale);
                }
            }
            FrameTarget::Vector(page) => {
                let path = rounded_rect(x, y, width, height);
                page.fill(path.clone(), LEGEND_BACKGROUND);
                page.stroke(path, LEGEND_BORDER, 1.0, None, None);
            }
        }
        let text_width = (width - 12.0 - LEGEND_SAMPLE_LENGTH - LEGEND_TEXT_GAP).max(10.0);
        for (index, (name, _, series)) in rows.into_iter().enumerate() {
            let row_top = y + 4.0 + index as f32 * row;
            let center = row_top + row * 0.5;
            let color = series.data.color;
            if matches!(
                series.geometry,
                SeriesGeometry::Bar { .. } | SeriesGeometry::Histogram { .. }
            ) {
                if let Some(rect) = Rect::from_xywh(x + 6., center - 3., LEGEND_SAMPLE_LENGTH, 6.) {
                    target.bar(rect, color, 0.8, scale as f32, true);
                }
            } else if series.data.show_line || matches!(series.geometry, SeriesGeometry::Fit { .. })
            {
                match target {
                    FrameTarget::Raster(image) => {
                        let [w, h] = [image.width() as i32, image.height() as i32];
                        axis_stroke(
                            image,
                            [x + 6.0, center, x + 6.0 + LEGEND_SAMPLE_LENGTH, center]
                                .map(|v| f64::from(v) * scale),
                            2.0 * scale,
                            None,
                            [0, 0, w, h],
                            premultiply(color),
                        );
                    }
                    FrameTarget::Vector(page) => {
                        let mut sample = PathBuilder::new();
                        sample.move_to(x + 6.0, center);
                        sample.line_to(x + 6.0 + LEGEND_SAMPLE_LENGTH, center);
                        if let Some(path) = sample.finish() {
                            page.stroke(path, color, 2.0, None, None);
                        }
                    }
                }
            }
            if let (Some(marker), Some(path)) = (series.data.marker, &series.marker_path) {
                target.markers(
                    std::iter::once([x + 6.0 + LEGEND_SAMPLE_LENGTH * 0.5, center]),
                    path,
                    marker,
                    color,
                    None,
                    device_transform.sx,
                    self.options.antialias,
                )?;
            }
            let display = self.ellipsize(name, pixels, text_width);
            let display = self.font.design_run(&display, pixels);
            target.text(
                &self.font,
                &display,
                [
                    x + 6.0 + LEGEND_SAMPLE_LENGTH + LEGEND_TEXT_GAP,
                    row_top + self.font.document_baseline(pixels, row),
                ]
                .map(f64::from),
                LEGEND_TEXT,
                device_transform,
            );
        }
        Ok(())
    }
}

pub(crate) fn rect_bounds(rect: Rect) -> [f64; 4] {
    [rect.left(), rect.top(), rect.width(), rect.height()].map(f64::from)
}

pub(crate) enum FrameTarget {
    Raster(Pixmap),
    Vector(VectorPage),
}

impl FrameTarget {
    /// Fill a path given in logical pixels.
    pub(crate) fn fill(
        &mut self,
        path: &Path,
        color: [u8; 4],
        clip: Rect,
        scale: f32,
        antialias: bool,
    ) {
        match self {
            Self::Raster(image) => {
                let Some(mut mask) = Mask::new(image.width(), image.height()) else {
                    return;
                };
                let transform = Transform::from_scale(scale, scale);
                mask.fill_path(
                    &PathBuilder::from_rect(clip),
                    FillRule::Winding,
                    antialias,
                    transform,
                );
                let mut brush = paint(color);
                brush.anti_alias = antialias;
                image.fill_path(path, &brush, FillRule::Winding, transform, Some(&mask));
            }
            Self::Vector(page) => page.fill_clipped(path.clone(), color, Some(clip)),
        }
    }

    /// Stroke a path given in logical pixels.
    pub(crate) fn stroke_path(
        &mut self,
        path: Path,
        color: [u8; 4],
        width: f32,
        clip: Rect,
        scale: f32,
        antialias: bool,
    ) {
        match self {
            Self::Raster(image) => {
                let Some(mut mask) = Mask::new(image.width(), image.height()) else {
                    return;
                };
                let transform = Transform::from_scale(scale, scale);
                let clip = PathBuilder::from_rect(clip);
                mask.fill_path(&clip, FillRule::Winding, antialias, transform);
                let mut brush = paint(color);
                brush.anti_alias = antialias;
                let stroke = Stroke {
                    width,
                    ..Stroke::default()
                };
                image.stroke_path(&path, &brush, &stroke, transform, Some(&mask));
            }
            Self::Vector(page) => page.stroke(path, color, f64::from(width), None, Some(clip)),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn error_bars(
        &mut self,
        errors: &[ErrorBar],
        domain: [f64; 4],
        plot: Rect,
        color: [u8; 4],
        width: f64,
        scale: f32,
        options: &ChartOptions,
    ) -> Result<(), &'static str> {
        let geometry = rect_bounds(plot);
        for error in errors {
            let axis = error.axis;
            let [low, high] = [domain[2 * axis], domain[2 * axis + 1]];
            let across = error.center[1 - axis];
            let limits = [domain[2 - 2 * axis], domain[3 - 2 * axis]];
            if error.ends[1] < low
                || error.ends[0] > high
                || !(limits[0]..=limits[1]).contains(&across)
            {
                continue;
            }
            let pixel = |v: f64| {
                let point = if axis == 0 { [v, across] } else { [across, v] };
                mapped(point[0], point[1], domain, geometry)
            };
            let mut line = |a: [f64; 2], b: [f64; 2]| {
                let points = [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[0].max(b[0]),
                    a[1].max(b[1]),
                ];
                let clip = Some(plot);
                self.stroke(&points, color, width, scale, None, clip, options.antialias)
            };
            line(
                pixel(error.ends[0].max(low)),
                pixel(error.ends[1].min(high)),
            )?;
            for end in error.ends {
                // A cap marks a true end, not the edge of the view.
                if (low..=high).contains(&end) {
                    let (mut a, mut b) = (pixel(end), pixel(end));
                    a[1 - axis] -= ERROR_CAP;
                    b[1 - axis] += ERROR_CAP;
                    line(a, b)?;
                }
            }
        }
        Ok(())
    }

    fn bar(
        &mut self,
        rect: Rect,
        [r, g, b, a]: [u8; 4],
        opacity: f32,
        scale: f32,
        antialias: bool,
    ) {
        let alpha = (f32::from(a) * opacity).round() as u8;
        match self {
            Self::Raster(image) => {
                let mut brush = tiny_skia::Paint {
                    anti_alias: antialias,
                    ..Default::default()
                };
                brush.set_color_rgba8(r, g, b, alpha);
                image.fill_rect(rect, &brush, Transform::from_scale(scale, scale), None);
            }
            Self::Vector(page) => page.fill(PathBuilder::from_rect(rect), [r, g, b, alpha]),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn markers(
        &mut self,
        points: impl Iterator<Item = [f32; 2]>,
        path: &Path,
        style: MarkerStyle,
        color: [u8; 4],
        clip: Option<Rect>,
        scale: f32,
        antialias: bool,
    ) -> Result<(), &'static str> {
        let bounds = path.bounds();
        let margin = style.outline_margin() + if antialias { scale.recip() } else { 0.0 };
        let points = points.filter(|&[x, y]| {
            clip.is_none_or(|rect| {
                x + bounds.right() + margin >= rect.left()
                    && x + bounds.left() - margin <= rect.right()
                    && y + bounds.bottom() + margin >= rect.top()
                    && y + bounds.top() - margin <= rect.bottom()
            })
        });
        match self {
            Self::Raster(image) => {
                let mask = if let Some(rect) = clip {
                    let mut mask = Mask::new(image.width(), image.height())
                        .ok_or("Invalid marker clip dimensions")?;
                    mask.fill_path(
                        &PathBuilder::from_rect(rect),
                        FillRule::Winding,
                        antialias,
                        Transform::from_scale(scale, scale),
                    );
                    Some(mask)
                } else {
                    None
                };
                let mut fill = paint(color);
                fill.anti_alias = antialias;
                let outline = style.outline.map(|color| {
                    let mut brush = paint(color);
                    brush.anti_alias = antialias;
                    brush
                });
                let stroke = Stroke {
                    width: style.outline_width,
                    line_join: LineJoin::Bevel,
                    ..Stroke::default()
                };
                for [x, y] in points {
                    let placement = Transform::from_translate(x, y).post_scale(scale, scale);
                    image.fill_path(path, &fill, FillRule::Winding, placement, mask.as_ref());
                    if let Some(outline) = &outline {
                        image.stroke_path(path, outline, &stroke, placement, mask.as_ref());
                    }
                }
            }
            Self::Vector(page) => {
                let outline = style
                    .outline
                    .map(|color| (color, f64::from(style.outline_width)));
                page.markers(path.clone(), color, outline, points.collect(), clip);
            }
        }
        Ok(())
    }
    fn text(
        &mut self,
        font: &Font<'_>,
        run: &GlyphRun,
        baseline: [f64; 2],
        color: [u8; 4],
        transform: Transform,
    ) {
        match self {
            Self::Raster(image) => font.paint(image, run, baseline, color, transform),
            Self::Vector(page) => {
                if let Some(path) = font.vector_path(run, baseline, transform) {
                    page.fill(path, color);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stroke(
        &mut self,
        points: &[f64],
        color: [u8; 4],
        width: f64,
        scale: f32,
        dash: Option<&[f64]>,
        clip: Option<Rect>,
        antialias: bool,
    ) -> Result<(), &'static str> {
        match self {
            Self::Raster(image) => {
                raster_stroke(image, points, color, width, scale, dash, clip, antialias)
            }
            Self::Vector(page) => {
                let mut path = PathBuilder::new();
                path.move_to(points[0] as f32, points[1] as f32);
                for point in points[2..].as_chunks::<2>().0 {
                    path.line_to(point[0] as f32, point[1] as f32);
                }
                if points.len() > 4 && points[..2] == points[points.len() - 2..] {
                    path.close();
                }
                if let Some(path) = path.finish() {
                    page.stroke(path, color, width, dash.map(|p| [p[0], p[1]]), clip);
                }
                Ok(())
            }
        }
    }

    fn data_line(
        &mut self,
        x: &[f64],
        y: &[f64],
        view: LineView,
        ordered: bool,
        scale: f64,
    ) -> Result<(), &'static str> {
        match self {
            Self::Raster(image) => draw_chart_line(image, x, y, view, ordered, scale),
            Self::Vector(page) => {
                let mut path = PathBuilder::new();
                let mut connected = false;
                for (&x, &y) in x.iter().zip(y) {
                    if !x.is_finite() || !y.is_finite() {
                        connected = false;
                        continue;
                    }
                    let [px, py] = mapped(x, y, view.domain, view.plot).map(|v| v as f32);
                    if !px.is_finite() || !py.is_finite() {
                        return Err("Invalid projected vector data");
                    }
                    if connected {
                        path.line_to(px, py);
                    } else {
                        path.move_to(px, py);
                    }
                    connected = true;
                }
                if let Some(path) = path.finish() {
                    let [x, y, w, h] = view.clip.map(|v| v as f32);
                    let clip = Rect::from_xywh(x, y, w, h).ok_or("Invalid data clip")?;
                    page.stroke(path, view.color, f64::from(view.width), None, Some(clip));
                }
                Ok(())
            }
        }
    }
}

fn source_bounds(x: &[f64], y: &[f64]) -> Result<(Option<[f64; 4]>, bool), &'static str> {
    if x.len() != y.len() {
        return Err("Expected equally sized X and Y columns");
    }
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    let mut ordered = true;
    let mut previous = f64::NEG_INFINITY;
    for (&x, &y) in x.iter().zip(y) {
        ordered &= x.is_finite() && x >= previous;
        previous = x;
        if x.is_finite() && y.is_finite() {
            min = [min[0].min(x), min[1].min(y)];
            max = [max[0].max(x), max[1].max(y)];
        }
    }
    Ok((
        min[0]
            .is_finite()
            .then_some([min[0], max[0], min[1], max[1]]),
        ordered,
    ))
}

/// Decade ticks with 2 to 9 multiples as minor ticks. Views under one decade
/// return `None` unless they contain at least two 1-2-5 multiples.
fn decade_ticks(low: f64, high: f64, pixels: f64) -> Option<(Vec<f64>, Vec<f64>)> {
    let first = low.floor() as i64;
    let last = high.ceil() as i64;
    let multiples = |factors: &[f64]| -> Vec<f64> {
        (first..=last)
            .flat_map(|decade| factors.iter().map(move |f| decade as f64 + f.log10()))
            .filter(|v| (low..=high).contains(v))
            .collect()
    };
    if high - low < 1.0 {
        let major = multiples(&[1., 2., 5.]);
        return (major.len() >= 2).then_some((major, Vec::new()));
    }
    let most = (pixels / 45.0).max(2.0);
    let step = ((high - low) / most).ceil().max(1.0) as i64;
    let major = (first..=last)
        .filter(|decade| decade.rem_euclid(step) == 0)
        .map(|decade| decade as f64)
        .filter(|v| (low..=high).contains(v))
        .collect();
    let minor = if step == 1 {
        multiples(&[2., 3., 4., 5., 6., 7., 8., 9.])
    } else {
        Vec::new()
    };
    Some((major, minor))
}

/// Zero and the powers of ten beyond the linear part of a symmetric log axis.
fn symlog_ticks(threshold: f64, low: f64, high: f64, pixels: f64) -> Option<(Vec<f64>, Vec<f64>)> {
    let scale = AxisScale::SymLog(threshold);
    let largest = scale.invert(low.abs().max(high.abs())).log10();
    let first = threshold.log10().ceil();
    if !largest.is_finite() {
        return None;
    }
    let decades = (0..=600).map(|i| first + f64::from(i));
    let decades: Vec<_> = decades.take_while(|d| *d <= largest + 1e-9).collect();
    let most = (pixels / 90.0).max(1.0);
    let step = (decades.len() as f64 / most).ceil().max(1.0) as usize;
    let positive: Vec<_> = decades
        .iter()
        .step_by(step)
        .map(|d| scale.transform(10_f64.powf(*d)))
        .collect();
    let all = positive.iter().rev().map(|v| -v).chain([0.0]);
    let all = all.chain(positive.iter().copied());
    let major: Vec<_> = all.filter(|v| (low..=high).contains(v)).collect();
    (major.len() >= 2).then_some((major, Vec::new()))
}

/// Transformed bounds with room for markers, caps, outliers and bar tops at the
/// edge. Plain lines keep the exact data limits.
fn padded_bounds(plot: &PlotResult<'_>) -> [f64; 4] {
    let scales = plot.scales();
    let mut auto: [f64; 4] = std::array::from_fn(|i| scales[i / 2].transform(plot.bounds[i]));
    let config = plot.request.config;
    let entries = plot.request.entries;
    let padded = match config.kind {
        PlotKind::Scatter | PlotKind::LineMarkers | PlotKind::ScatterFit => [true; 2],
        PlotKind::Histogram => [false, true],
        kind if kind.is_categorical() => [false, true],
        _ => [
            entries.iter().any(|e| e.x_err.is_some()),
            entries.iter().any(|e| e.y_err.is_some()),
        ],
    };
    let on_baseline = matches!(
        config.kind,
        PlotKind::Bar | PlotKind::Histogram | PlotKind::MeanBar | PlotKind::MeanSd
    );
    for axis in (0..2).filter(|&axis| padded[axis]) {
        let [low, high] = [auto[2 * axis], auto[2 * axis + 1]];
        let padding = (high - low) * 0.04;
        // Bars keep standing on their zero line or the logarithmic edge.
        let pinned = axis == 1
            && on_baseline
            && (plot.bounds[2] == 0.0 || scales[1] == AxisScale::Log10 && config.kind.is_summary());
        if !(pinned || config.zero_origin[axis] && plot.bounds[2 * axis] == 0.0) {
            auto[2 * axis] = low - padding;
        }
        auto[2 * axis + 1] = high + padding;
    }
    auto
}

fn error_bars(
    entry: &carbonplot_core::main_plot::SeriesEntry<'_>,
    scales: [AxisScale; 2],
) -> Vec<ErrorBar> {
    if entry.x_err.is_none() && entry.y_err.is_none() {
        return Vec::new();
    }
    let mut bars = Vec::new();
    for (i, (&x, &y)) in entry.x.iter().zip(entry.y).enumerate() {
        if !scales[0].accepts(x) || !scales[1].accepts(y) {
            continue;
        }
        let center = [scales[0].transform(x), scales[1].transform(y)];
        for (axis, (value, error)) in [x, y].into_iter().zip(entry.errors_at(i)).enumerate() {
            if let Some(error) = error {
                bars.push(ErrorBar {
                    center,
                    axis,
                    ends: [value - error, value + error].map(|v| scales[axis].transform(v)),
                });
            }
        }
    }
    bars
}

pub(crate) fn polygon_path(points: &[[f64; 2]]) -> Option<Path> {
    let mut path = PathBuilder::new();
    push_polygon(&mut path, points);
    path.finish()
}

pub(crate) fn push_polygon(path: &mut PathBuilder, points: &[[f64; 2]]) {
    for (index, point) in points.iter().enumerate() {
        let [x, y] = point.map(|v| v as f32);
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.close();
}

fn grid_segment(plot: Rect, offset: f64, vertical: bool) -> ([f64; 2], [f64; 2]) {
    if vertical {
        (
            [offset, f64::from(plot.top())],
            [offset, f64::from(plot.bottom())],
        )
    } else {
        (
            [f64::from(plot.left()), offset],
            [f64::from(plot.right()), offset],
        )
    }
}

mod legend;
pub use legend::LegendPosition;
#[allow(clippy::too_many_arguments)]
mod raster;
use raster::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_bounds_keep_extrema_and_nonfinite_rows_do_not_set_limits() {
        let (bounds, ordered) =
            source_bounds(&[0.0, 1.0, 2.0, 3.0], &[f64::NAN, -4.0, 9.0, 6.0]).unwrap();
        assert_eq!(bounds, Some([1.0, 3.0, -4.0, 9.0]));
        assert!(ordered);
        assert!(!source_bounds(&[9.0, 2.0], &[1.0, 2.0]).unwrap().1);
        assert!(source_bounds(&[0.0], &[f64::NAN]).unwrap().0.is_none());
    }

    #[test]
    fn decade_ticks_cover_wide_narrow_and_tiny_views() {
        let (major, minor) = decade_ticks(0.0, 3.0, 600.0).unwrap();
        assert_eq!(major, [0.0, 1.0, 2.0, 3.0]);
        assert_eq!(minor.len(), 24);
        let (major, minor) = decade_ticks(0.0, 100.0, 450.0).unwrap();
        assert_eq!((major.len(), minor.len()), (11, 0));
        let (major, _) = decade_ticks(0.1, 0.9, 600.0).unwrap();
        assert_eq!(major, [2_f64.log10(), 5_f64.log10()]);
        assert!(decade_ticks(0.8, 0.9, 600.0).is_none());
        let scale = AxisScale::SymLog(1.0);
        let end = scale.transform(1000.0);
        let (major, _) = symlog_ticks(1.0, -end, end, 900.0).unwrap();
        let labels: Vec<_> = major.iter().map(|&v| scale.label(v)).collect();
        let expected = "-1000 -100 -10 -1 0 1 10 100 1000";
        assert_eq!(labels.join(" "), expected);
    }

    #[cfg(windows)]
    mod typed {
        use super::*;
        use carbonplot_core::{field::FieldRequest, main_plot::*};

        fn font() -> Vec<u8> {
            std::fs::read("C:/Windows/Fonts/arial.ttf").unwrap()
        }

        fn count(image: &Pixmap, color: [u8; 4]) -> usize {
            let pixels = image.data().as_chunks::<4>().0;
            pixels.iter().filter(|pixel| **pixel == color).count()
        }

        fn svg(chart: &Chart<'_>) -> String {
            let mut svg = Vec::new();
            chart.write_svg(&mut svg, None, None).unwrap();
            let mut pdf = Vec::new();
            chart.write_pdf(&mut pdf, None, None).unwrap();
            assert!(pdf.starts_with(b"%PDF"));
            String::from_utf8(svg).unwrap()
        }

        #[test]
        fn series_use_their_style_or_distinct_automatic_colors() {
            let font = font();
            let entry = |y, style| SeriesEntry {
                x: &[0., 1.],
                y,
                style,
                ..Default::default()
            };
            let red = [220, 38, 38, 255];
            let entries = [
                entry(&[0., 0.], SeriesStyle::default()),
                entry(&[1., 1.], SeriesStyle::default()),
                entry(
                    &[2., 2.],
                    SeriesStyle {
                        color: Some(red),
                        line_width: Some(4.),
                    },
                ),
            ];
            let plot = PlotRequest {
                config: PlotConfig::default(),
                entries: &entries,
            }
            .prepare()
            .unwrap();
            let options = ChartOptions {
                color: [1, 2, 3, 255],
                line_width: 3.,
                bounds: Some([0., 1., -1., 3.]),
                ..Default::default()
            };
            let chart = Chart::from_plot(&plot, &font, &options).unwrap();
            assert_eq!(chart.series[2].data.line_width, 4.);
            let image = chart.render(None).unwrap();
            for color in [options.color, series_color(1), red] {
                assert!(count(&image, color) > 400, "{color:?}");
            }
        }

        #[test]
        fn every_summary_kind_fills_all_series_and_labels_categories() {
            let font = font();
            let entries = [
                ("Alpha", &[1., 2., 3., 4., 30.][..]),
                ("Beta", &[5., 6., 8., 9., 11.][..]),
            ]
            .map(|(name, y)| SeriesEntry {
                id: name,
                name,
                y,
                ..Default::default()
            });
            for kind in [
                PlotKind::Box,
                PlotKind::Violin,
                PlotKind::Histogram,
                PlotKind::MeanBar,
                PlotKind::MeanSd,
            ] {
                let config = PlotConfig {
                    kind,
                    ..Default::default()
                };
                let plot = PlotRequest {
                    config,
                    entries: &entries,
                }
                .prepare()
                .unwrap();
                let chart = Chart::from_plot(&plot, &font, &ChartOptions::default()).unwrap();
                let image = chart.render(None).unwrap();
                let blank = chart.render(Some([90., 91., 90., 91.])).unwrap();
                assert!(image.data() != blank.data(), "{kind:?}");
                let svg = svg(&chart);
                for index in 0..2 {
                    let [r, g, b, _] = series_color(index);
                    let fill = format!("fill=\"#{r:02x}{g:02x}{b:02x}\"");
                    assert!(svg.contains(&fill), "{kind:?} {fill}");
                }
                assert_eq!(chart.categories.is_some(), kind != PlotKind::Histogram);
            }
        }

        #[test]
        fn log_axis_draws_bars_and_clamps_error_ends() {
            let font = font();
            let entries = [SeriesEntry {
                x: &[1., 2.],
                y: &[10., 1000.],
                y_err: Some(&[20., 100.]),
                ..Default::default()
            }];
            let mut config = PlotConfig {
                kind: PlotKind::Bar,
                ..Default::default()
            };
            config.scales[1] = AxisScale::Log10;
            let plot = PlotRequest {
                config,
                entries: &entries,
            }
            .prepare()
            .unwrap();
            let chart = Chart::from_plot(&plot, &font, &ChartOptions::default()).unwrap();
            assert_eq!(chart.series[0].errors[0].ends[0], f64::NEG_INFINITY);
            let svg = svg(&chart);
            assert!(!svg.contains("NaN") && !svg.contains("inf"));
            assert_eq!(svg.matches("fill=\"#2563eb\"").count(), 2);
            chart.render(None).unwrap();
        }

        #[test]
        fn fields_leave_missing_cells_empty_and_follow_the_color_scale() {
            let font = font();
            let field = FieldRequest {
                x: &[0., 1.],
                y: &[0., 1.],
                z: &[0., 1., f64::NAN, 1.],
            }
            .prepare()
            .unwrap();
            let options = ChartOptions {
                grid: false,
                ..Default::default()
            };
            let style = crate::FieldOptions {
                colors: vec![[255, 0, 0], [0, 0, 255]],
                ..Default::default()
            };
            let chart = Chart::from_field(&field, &font, &options, &style).unwrap();
            let image = chart.render(None).unwrap();
            let [left, top, width, height] = chart.plot_bounds(None).unwrap();
            let pixel = |fx: f64, fy: f64| {
                let x = (left + width * fx) as usize;
                let y = (top + height * fy) as usize;
                image.data().as_chunks::<4>().0[y * image.width() as usize + x]
            };
            // Rows ascend with Y, so the missing sample is at the upper left.
            assert_eq!(pixel(0.25, 0.25), WHITE);
            assert_eq!(pixel(0.25, 0.75), [255, 0, 0, 255]);
            assert_eq!(pixel(0.75, 0.75), [0, 0, 255, 255]);
            assert!(svg(&chart).contains("#ff0000"));

            let contour = crate::FieldOptions {
                style: crate::FieldStyle::Contour(4),
                ..style
            };
            assert!(Chart::from_field(&field, &font, &options, &contour).is_ok());
            let levels = crate::FieldOptions {
                style: crate::FieldStyle::Levels(vec![0., 0.5, 2.]),
                ..contour.clone()
            };
            assert!(Chart::from_field(&field, &font, &options, &levels).is_ok());
            let single = FieldRequest {
                x: &[0.],
                y: &[0.],
                z: &[3.],
            }
            .prepare()
            .unwrap();
            assert!(Chart::from_field(&single, &font, &options, &contour).is_err());
        }

        #[test]
        fn panels_place_each_chart_in_its_cell() {
            let font = font();
            let colors = [[200, 0, 0, 255], [0, 150, 0, 255], [0, 0, 200, 255]];
            let charts = || -> Vec<_> {
                colors
                    .iter()
                    .map(|&color| {
                        let options = ChartOptions {
                            color,
                            line_width: 4.,
                            ..Default::default()
                        };
                        Chart::new(&[0., 1.], &[0., 1.], &font, &options).unwrap()
                    })
                    .collect()
            };
            let panels = crate::Panels::new(charts(), 2, [800, 600]).unwrap();
            let image = panels.render(2.).unwrap();
            assert_eq!([image.width(), image.height()], [1600, 1200]);
            let pixels = image.data().as_chunks::<4>().0;
            for (index, color) in colors.into_iter().enumerate() {
                let inside = |i: usize| (i % 1600) / 800 + i / 1600 / 600 * 2 == index;
                let found: Vec<_> = (0..pixels.len()).filter(|&i| pixels[i] == color).collect();
                assert!(found.len() > 100 && found.into_iter().all(inside));
            }
            let mut svg = Vec::new();
            panels.write_svg(&mut svg).unwrap();
            assert!(String::from_utf8(svg).unwrap().contains("#0000c8"));
            assert!(crate::Panels::new(charts(), 0, [800, 600]).is_err());
            assert!(crate::Panels::new(Vec::new(), 1, [800, 600]).is_err());
        }
    }

    #[cfg(windows)]
    #[test]
    fn multi_series_draws_both_styles_and_uses_raw_union_bounds() {
        let font = std::fs::read(
            std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/segoeui.ttf"),
        )
        .unwrap();
        let blue = [37, 99, 235, 255];
        let red = [220, 38, 38, 255];
        let options = ChartOptions::default();
        let chart = Chart::from_series(
            [
                ChartSeries {
                    x: &[0.0, 2.0],
                    y: &[-1.0, -1.0],
                    legend: Some("Force".into()),
                    color: blue,
                    line_width: 2.0,
                    show_line: true,
                    marker: None,
                },
                ChartSeries {
                    x: &[2.0, 0.0],
                    y: &[3.0, 3.0],
                    legend: Some("Δ".into()),
                    color: red,
                    line_width: 3.0,
                    show_line: true,
                    marker: None,
                },
            ],
            &font,
            &options,
        )
        .unwrap();
        assert_eq!(chart.domain(None), [0.0, 2.0, -1.0, 3.0]);
        let domain = Some([-1.0, 3.0, -2.0, 4.0]);
        let image = chart.render(domain).unwrap();
        for color in [red, blue] {
            // A legend sample alone covers far fewer than these data pixels.
            assert!(
                image
                    .data()
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .filter(|pixel| **pixel == color)
                    .count()
                    > 100
            );
        }
        let mut svg = Vec::new();
        chart.write_svg(&mut svg, domain, None).unwrap();
        let svg = String::from_utf8(svg).unwrap().to_lowercase();
        assert!(svg.contains("#2563eb") && svg.contains("#dc2626"));
    }

    #[cfg(windows)]
    #[test]
    fn scatter_emits_finite_visible_points_as_clipped_vector_markers() {
        let font = std::fs::read(
            std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts/segoeui.ttf"),
        )
        .unwrap();
        let options = ChartOptions {
            show_line: false,
            marker: Some(MarkerStyle {
                shape: crate::MarkerShape::Diamond,
                outline: Some(FRAME),
                ..MarkerStyle::default()
            }),
            bounds: Some([0.0, 1.0, 0.0, 1.0]),
            ..ChartOptions::default()
        };
        let x = [0.0, 0.5, 0.75, 8.0];
        let y = [0.5, 0.5, f64::NAN, 0.5];
        let chart = Chart::new(&x, &y, &font, &options).unwrap();
        let mut svg = Vec::new();
        chart.write_svg(&mut svg, None, None).unwrap();
        let svg = String::from_utf8(svg).unwrap();
        let fills: Vec<_> = svg
            .lines()
            .filter(|line| line.contains("fill=\"#2563eb\""))
            .collect();
        // One definition for both visible points, and the legend sample.
        assert_eq!(fills.len(), 2);
        assert_eq!(svg.matches("<use ").count(), 3);
        assert_eq!(svg.matches("<g clip-path=").count(), 1);
        assert!(!svg.contains("stroke=\"#2563eb\""));
        let raster = chart.render(None).unwrap();
        let [left, top, width, height] = chart.plot_bounds(None).unwrap();
        let row = (top + height * 0.5) as usize;
        let stride = raster.width() as usize;
        let pixel = |x: usize| &raster.data()[4 * (row * stride + x)..][..4];
        assert_eq!(pixel((left + width * 0.5) as usize), options.color);
        let no_markers = ChartOptions {
            marker: None,
            ..options
        };
        let reference = Chart::new(&x, &y, &font, &no_markers)
            .unwrap()
            .render(None)
            .unwrap();
        let first = 4 * row * stride;
        let last = first + 4 * left as usize;
        assert_eq!(&raster.data()[first..last], &reference.data()[first..last]);
    }
}
