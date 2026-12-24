use super::{
    axis::{time_ticks, AxisOptions},
    blend_pixel,
    chart_line::draw_chart_line,
    layer::{projected, Layer, Mark, Painter, Pen, Swatch},
    premultiply, premultiply_with_opacity,
    text::{paint, Font, GlyphRun},
    theme::{FrameStyle, Theme},
    vector::{StrokeStyle, VectorPage},
    LineView, MarkerStyle,
};
use carbonplot_core::{
    axes::{main_grid_ticks, nice_ticks_with_step, tick_labels},
    main_plot::{scaled_histogram_bar, AxisScale, PlotKind, PlotResult, SeriesGeometry},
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
use std::{
    io::{self, Write},
    sync::Arc,
};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Pixmap, Rect, Stroke, Transform,
};

const LEGEND_SAMPLE_LENGTH: f32 = 35.0;
const LEGEND_TEXT_GAP: f32 = 4.0;
const AXIS_TITLE_GAP: f32 = 2.0;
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
    /// Text sizes, palette and the look of everything around the data. The
    /// chart color, background and line width above are separate. Use
    /// [`ChartOptions::themed`] to take them from a theme.
    pub theme: Theme,
    pub x_axis: AxisOptions,
    pub y_axis: AxisOptions,
    /// Right axis for layers with [`Layer::secondary`].
    pub y2_axis: AxisOptions,
    pub y2_label: String,
    pub colorbar_label: String,
    /// Draw the frame, ticks, grid and axis titles.
    pub axes: bool,
    /// One X unit is as long as one Y unit. Automatic bounds widen to fit.
    pub equal_aspect: bool,
    /// Mark Y zero with a line when it is inside the view.
    pub zero_line: bool,
    /// Leave out samples and markers that cannot change the picture.
    pub simplify: bool,
}

impl ChartOptions {
    /// Default options with the colors and sizes of `theme`.
    pub fn themed(theme: Theme) -> Self {
        Self {
            color: theme.color(0),
            background: theme.background,
            line_width: theme.line_width,
            marker: None,
            theme,
            ..Self::default()
        }
    }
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
            theme: Theme::default(),
            x_axis: AxisOptions::default(),
            y_axis: AxisOptions::default(),
            y2_axis: AxisOptions::default(),
            y2_label: String::new(),
            colorbar_label: String::new(),
            axes: true,
            equal_aspect: false,
            zero_line: true,
            simplify: true,
        }
    }
}

/// Mapping from data values to logical pixels for one pair of axes.
#[derive(Clone, Copy)]
pub(crate) struct Space {
    pub scales: [AxisScale; 2],
    /// View in transformed coordinates.
    pub domain: [f64; 4],
    /// Plot rectangle. An inverted axis starts at the far side and has a
    /// negative size.
    pub geometry: [f64; 4],
    pub plot: Rect,
    pub scale: f32,
    pub antialias: bool,
}

impl Space {
    /// Raw data to pixels. Values below a logarithmic axis reach its edge.
    pub fn place(&self, x: f64, y: f64) -> [f64; 2] {
        let floor = |v: f64, low: f64| if v == f64::NEG_INFINITY { low } else { v };
        let x = floor(self.scales[0].transform(x), self.domain[0]);
        let y = floor(self.scales[1].transform(y), self.domain[2]);
        mapped(x, y, self.domain, self.geometry)
    }

    /// Both axes increase to the right and upward.
    pub fn is_forward(&self) -> bool {
        self.geometry[2] > 0. && self.geometry[3] > 0.
    }

    /// Transformed columns, or `None` when the data can be used as it is.
    pub fn display(&self, x: &[f64], y: &[f64]) -> Option<[Vec<f64>; 2]> {
        if self.scales == [AxisScale::Linear; 2] {
            return None;
        }
        let convert = |scale: AxisScale, values: &[f64]| {
            let place = |&v: &f64| {
                if scale.accepts(v) {
                    scale.transform(v)
                } else {
                    f64::NAN
                }
            };
            values.iter().map(place).collect()
        };
        Some([convert(self.scales[0], x), convert(self.scales[1], y)])
    }

    pub fn line_view(&self, color: [u8; 4], width: f32) -> LineView {
        let [left, top, w, h] = rect_bounds(self.plot);
        LineView {
            domain: self.domain,
            plot: self.geometry,
            clip: [left - 1.0, top - 1.0, w + 2.0, h + 2.0],
            color,
            width,
            miter_limit: 2.0,
            antialias: u8::from(self.antialias),
        }
    }
}

/// Tick positions in transformed coordinates.
#[derive(Default)]
struct Ticks {
    major: Vec<f64>,
    minor: Vec<f64>,
    labels: Vec<String>,
}

/// Steps from low to high: start and end as fractions, and color.
pub(crate) struct Colorbar {
    pub limits: [f64; 2],
    pub steps: Vec<([f64; 2], [u8; 4])>,
}

/// The right-hand Y axis.
const SECONDARY: usize = 2;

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
    layers: Vec<Arc<Layer<'a>>>,
    /// `auto` is a placeholder until a layer brings an extent.
    empty: bool,
    /// Automatic range of the right axis.
    secondary: Option<[f64; 2]>,
    colorbar: Option<Colorbar>,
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
                options.theme.color(index)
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

    /// A chart made of layers. The axis options set the scales.
    pub fn from_layers(
        layers: impl IntoIterator<Item = impl Into<Arc<Layer<'a>>>>,
        font: &'a [u8],
        options: &ChartOptions,
    ) -> Result<Self, &'static str> {
        let mut chart = Self::assemble([], Some([0., 1., 0., 1.]), font, options)?;
        chart.scales = [options.x_axis.scale, options.y_axis.scale];
        chart.empty = true;
        for layer in layers {
            chart.push(layer)?;
        }
        if chart.empty && chart.secondary.is_none() {
            return Err("Chart needs at least one finite value on its axes");
        }
        Ok(chart)
    }

    /// Draw `layer` over the chart and widen the automatic bounds for it.
    pub fn push(&mut self, layer: impl Into<Arc<Layer<'a>>>) -> Result<(), &'static str> {
        let layer = layer.into();
        layer.validate()?;
        let mut scales = self.scales;
        if layer.secondary {
            scales[1] = self.options.y2_axis.scale;
        }
        let plot = Rect::from_xywh(0., 0., 1., 1.).ok_or("Invalid plot")?;
        let space = Space {
            scales,
            domain: [0., 1., 0., 1.],
            geometry: [0., 0., 1., 1.],
            plot,
            scale: 1.,
            antialias: true,
        };
        if let Some(extent) = layer.extent(&space) {
            if !extent.iter().all(|v| v.is_finite())
                || !(extent[1] - extent[0]).is_finite()
                || !(extent[3] - extent[2]).is_finite()
            {
                return Err("The data range is too large for an axis");
            }
            let join = |a: [f64; 2], b: [f64; 2]| [a[0].min(b[0]), a[1].max(b[1])];
            let [x, y] = [[extent[0], extent[1]], [extent[2], extent[3]]];
            let old = self.auto;
            let old_x = if self.empty && self.secondary.is_none() {
                x
            } else {
                join([old[0], old[1]], x)
            };
            let old_y = if layer.secondary {
                self.secondary = Some(self.secondary.map_or(y, |s| join(s, y)));
                [old[2], old[3]]
            } else if self.empty {
                self.empty = false;
                y
            } else {
                join([old[2], old[3]], y)
            };
            self.auto = [old_x[0], old_x[1], old_y[0], old_y[1]];
        }
        if self.colorbar.is_none() {
            let field = layer.marks.iter().find_map(|mark| match mark {
                Mark::Field(field) => Some(field.colorbar()),
                _ => None,
            });
            self.colorbar = field.or_else(|| {
                layer.color_scale.as_ref().map(|scale| Colorbar {
                    limits: scale.limits,
                    steps: crate::field::ramp_steps(&scale.colors),
                })
            });
        }
        self.layers.push(layer);
        Ok(())
    }

    /// Font for characters that the main font does not have.
    pub fn add_fallback_font(&mut self, font: &'a [u8]) -> Result<(), &'static str> {
        self.font.add_fallback(font)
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
        if options.width < 160 || options.height < 120 {
            return Err("A chart needs at least 160 by 120 pixels");
        }
        if options.dots_per_meter == 0
            || u64::from(options.width) * u64::from(options.height) > 268_435_456
        {
            return Err("Invalid chart dimensions, density or line width");
        }
        options.theme.validate()?;
        for axis in [&options.x_axis, &options.y_axis, &options.y2_axis] {
            axis.validate()?;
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
        let auto = known
            .or(auto)
            .ok_or("Chart needs at least one finite XY sample")?;
        Ok(Self {
            series: retained,
            auto,
            options: options.clone(),
            font: Font::parse(font)?,
            scales: [AxisScale::Linear; 2],
            categories: None,
            layers: Vec::new(),
            empty: false,
            secondary: None,
            colorbar: None,
            grid: json!({"x_tick": 5, "x_grid_subdivisions": 2}),
        })
    }

    /// Effective bounds after an optional pan or a chart-level manual view.
    pub fn domain(&self, view: Option<[f64; 4]>) -> [f64; 4] {
        let mut domain = view.or(self.options.bounds).unwrap_or(self.auto);
        if view.is_none() {
            let axes = [&self.options.x_axis, &self.options.y_axis];
            for (axis, settings) in axes.into_iter().enumerate() {
                if let Some(limits) = settings.limits {
                    let [low, high] = limits.map(|v| self.scales[axis].transform(v));
                    domain[2 * axis] = low;
                    domain[2 * axis + 1] = high;
                }
            }
        }
        for axis in domain.as_chunks_mut::<2>().0 {
            if axis[0] == axis[1] {
                *axis = widened(*axis);
            }
        }
        if self.options.equal_aspect {
            if let Ok((plot, _)) = self.layout(domain) {
                let [w, h] = [domain[1] - domain[0], domain[3] - domain[2]];
                let unit = (w / f64::from(plot.width())).max(h / f64::from(plot.height()));
                let extra = [
                    unit * f64::from(plot.width()) - w,
                    unit * f64::from(plot.height()) - h,
                ];
                for axis in 0..2 {
                    domain[2 * axis] -= extra[axis] / 2.;
                    domain[2 * axis + 1] += extra[axis] / 2.;
                }
            }
        }
        domain
    }

    /// View of the right axis that moves along with the left one.
    fn secondary_domain(&self, domain: [f64; 4]) -> Option<[f64; 2]> {
        let settings = &self.options.y2_axis;
        let automatic = self.secondary?;
        let [mut low, mut high] = settings.limits.map_or(automatic, |limits| {
            limits.map(|v| settings.scale.transform(v))
        });
        if low == high {
            [low, high] = widened([low, high]);
        }
        let home = self.domain(None);
        let place = |v: f64| low + (v - home[2]) / (home[3] - home[2]) * (high - low);
        Some([place(domain[2]), place(domain[3])])
    }

    fn space(&self, plot: Rect, domain: [f64; 4], scale: f32) -> Space {
        Space {
            scales: self.scales,
            domain,
            geometry: self.geometry(plot),
            plot,
            scale,
            antialias: self.options.antialias,
        }
    }

    /// Plot rectangle with the sides of inverted axes exchanged.
    fn geometry(&self, plot: Rect) -> [f64; 4] {
        let mut geometry = rect_bounds(plot);
        for (axis, settings) in [&self.options.x_axis, &self.options.y_axis]
            .into_iter()
            .enumerate()
        {
            if settings.invert {
                geometry[axis] += geometry[axis + 2];
                geometry[axis + 2] = -geometry[axis + 2];
            }
        }
        geometry
    }

    fn layer_space(&self, layer: &Layer<'_>, space: &Space) -> Space {
        let mut space = *space;
        if layer.secondary {
            if let Some([low, high]) = self.secondary_domain(space.domain) {
                space.domain[2] = low;
                space.domain[3] = high;
            }
            space.scales[1] = self.options.y2_axis.scale;
            let [_, top, _, height] = rect_bounds(space.plot);
            [space.geometry[1], space.geometry[3]] = if self.options.y2_axis.invert {
                [top + height, -height]
            } else {
                [top, height]
            };
        }
        space
    }

    /// Data values under a logical pixel, or `None` outside the plot.
    pub fn data_at(&self, view: Option<[f64; 4]>, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
        let domain = self.domain(view);
        let (plot, _) = self.layout(domain).ok()?;
        let [left, top, width, height] = rect_bounds(plot);
        if !(left..=left + width).contains(&x) || !(top..=top + height).contains(&y) {
            return None;
        }
        let [gx, gy, gw, gh] = self.geometry(plot);
        let tx = (x - gx) / gw;
        let ty = 1. - (y - gy) / gh;
        Some([
            self.scales[0].invert(domain[0] + tx * (domain[1] - domain[0])),
            self.scales[1].invert(domain[2] + ty * (domain[3] - domain[2])),
        ])
    }

    /// Logical pixel of a data value on the main axes.
    pub fn pixel_of(&self, view: Option<[f64; 4]>, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
        let domain = self.domain(view);
        let (plot, _) = self.layout(domain).ok()?;
        projected(self.space(plot, domain, 1.).place(x, y)).ok()
    }

    pub(crate) fn axis_options(&self) -> [&AxisOptions; 2] {
        [&self.options.x_axis, &self.options.y_axis]
    }

    pub(crate) fn names_on_y(&self) -> bool {
        self.options.y_axis.categories.is_some()
    }

    pub(crate) fn has_axes(&self) -> bool {
        self.options.axes
    }

    pub fn layers(&self) -> &[Arc<Layer<'a>>] {
        &self.layers
    }

    /// Logical pixel of a sample of `layer`, on the axis that it uses.
    pub(crate) fn layer_pixels(
        &self,
        view: Option<[f64; 4]>,
        layer: &Layer<'_>,
    ) -> Option<(Space, Rect)> {
        let domain = self.domain(view);
        let (plot, _) = self.layout(domain).ok()?;
        Some((self.layer_space(layer, &self.space(plot, domain, 1.)), plot))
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

    /// Ticks of the X, Y or right Y axis. `low..high` is its transformed view.
    fn ticks(&self, axis: usize, [low, high]: [f64; 2], size: [f64; 2]) -> Ticks {
        let settings = [
            &self.options.x_axis,
            &self.options.y_axis,
            &self.options.y2_axis,
        ][axis];
        let scale = if axis == SECONDARY {
            settings.scale
        } else {
            self.scales[axis]
        };
        let inside = |v: &f64| (low..=high).contains(v);
        if let Some(values) = &settings.ticks {
            let labels = settings.tick_labels.iter().flatten();
            let mut labels = labels.cloned().map(Some).chain(std::iter::repeat(None));
            let mut ticks = Ticks::default();
            let mut automatic = tick_labels(values).into_iter();
            for &value in values {
                let label = labels.next().flatten();
                let text = automatic.next().unwrap_or_default();
                let at = scale.transform(value);
                if scale.accepts(value) && inside(&at) {
                    ticks.major.push(at);
                    let text = label.unwrap_or_else(|| settings.format(value, text));
                    ticks.labels.push(text);
                }
            }
            return ticks;
        }
        let own = self.categories.as_ref().filter(|_| axis == 0);
        if let Some(names) = own.or(settings.categories.as_ref()) {
            let mut ticks = Ticks::default();
            for (index, name) in names.iter().enumerate() {
                if inside(&(index as f64)) {
                    ticks.major.push(index as f64);
                    ticks.labels.push(name.clone());
                }
            }
            return ticks;
        }
        let pixels = size[axis.min(1)];
        if settings.time && scale == AxisScale::Linear {
            // Dates are wider than they are high.
            let room = if axis == 0 { pixels } else { pixels * 2. };
            if let Some((major, labels)) = time_ticks(low, high, room) {
                return Ticks {
                    major,
                    minor: Vec::new(),
                    labels,
                };
            }
        }
        let ticks = match scale {
            AxisScale::Linear => None,
            AxisScale::Log10 => decade_ticks(low, high, pixels),
            AxisScale::SymLog(threshold) => symlog_ticks(threshold, low, high, pixels),
        };
        let name = ["x", "y", "y"][axis];
        let (major, minor) =
            ticks.unwrap_or_else(|| main_grid_ticks(&self.grid, name, low, high, size[0], size[1]));
        // One or two numbers do not show a scale, and too many run together.
        let room = pixels / if axis == 0 { 45. } else { 24. };
        let unfit = major.len() < 3 && pixels >= 40. || major.len() as f64 > room;
        let unfit = unfit && !self.layers.is_empty() && scale == AxisScale::Linear;
        let (major, minor) = if unfit {
            let (mut finer, ..) =
                nice_ticks_with_step(low, high, (room / 2.).clamp(3., 4.) as usize);
            finer.retain(inside);
            (finer, Vec::new())
        } else {
            (major, minor)
        };
        let mut labels = match scale {
            AxisScale::Linear => tick_labels(&major),
            scale => major.iter().map(|&v| scale.label(v)).collect(),
        };
        if settings.formats() {
            for (label, &value) in labels.iter_mut().zip(&major) {
                *label = settings.format(scale.invert(value), std::mem::take(label));
            }
        }
        Ticks {
            major,
            minor,
            labels,
        }
    }

    /// Named positions on X that have a limited width for their text.
    fn has_categories(&self) -> bool {
        self.categories.is_some() || self.options.x_axis.categories.is_some()
    }

    /// Height that rotated X tick labels need below the ticks.
    fn rotated_height(&self, runs: &[GlyphRun], height: f32) -> f32 {
        let angle = self.options.x_axis.rotation.to_radians();
        let widest = runs.iter().map(GlyphRun::width).fold(0.0_f32, f32::max);
        widest * angle.sin() + height * angle.cos()
    }

    /// Shorten `name` with an ellipsis until it fits in `width` pixels.
    fn ellipsize(&self, name: &str, pixels: f32, width: f32) -> String {
        if self.font.run(name, pixels).width() <= width {
            return name.to_owned();
        }
        let mut display = String::from('…');
        let mut prefix_length = 0;
        for character in name.chars().filter(|c| *c != '$') {
            display.insert(prefix_length, character);
            if self.font.run(&display, pixels).width() > width {
                display.remove(prefix_length);
                break;
            }
            prefix_length += character.len_utf8();
        }
        display
    }

    fn pixels_per_point(&self) -> f32 {
        (f64::from(self.options.dots_per_meter) * 0.0254).round() as f32 / 72.0
    }

    fn title_pixels(&self) -> f32 {
        let size = self.options.theme.title_size * self.pixels_per_point();
        size.round().max(1.0)
    }

    fn legend_pixels(&self) -> f32 {
        let size = self.options.theme.legend_size * self.pixels_per_point();
        size.round().max(1.0)
    }

    fn top_margin(&self) -> f32 {
        if self.options.title.is_empty() {
            if self.options.axes {
                18.0
            } else {
                10.0
            }
        } else {
            36.0_f32.max(self.font.height(self.title_pixels()) + 15.0)
        }
    }

    fn layout(&self, domain: [f64; 4]) -> Result<(Rect, [f32; 4]), &'static str> {
        let options = &self.options;
        let theme = &options.theme;
        let pixels_per_point = self.pixels_per_point();
        let tick_size = (theme.tick_size * pixels_per_point).round().max(1.0);
        let label_size = (theme.label_size * pixels_per_point).round().max(1.0);
        let tick_height = self.font.height(tick_size);
        let label_height = self.font.height(label_size);
        let sizes = [tick_size, label_size, tick_height, label_height];
        let top = self.top_margin();
        let width = options.width as f32;
        let height = options.height as f32;
        let margin = if options.axes { 22.0 } else { 10.0 };
        let beside = if options.legend_position == LegendPosition::OutsideRight {
            let pixels = self.legend_pixels();
            let rows = self.legend_rows(pixels);
            margin
                + self
                    .legend_size(&rows, pixels, width * 0.4)
                    .map_or(0.0, |[legend, _]| legend)
        } else {
            margin
        };
        let widest = |labels: &[String]| {
            let widths = labels
                .iter()
                .map(|text| self.font.run(text, tick_size).width());
            widths.fold(0.0_f32, f32::max)
        };
        let bar = |height: f32| {
            self.colorbar.as_ref().map(|bar| {
                let labels = tick_labels(&self.colorbar_ticks(bar, height));
                let title = if options.colorbar_label.is_empty() {
                    0.0
                } else {
                    label_height + 6.0
                };
                COLORBAR_GAP + COLORBAR_WIDTH + 14.0 + widest(&labels) + title
            })
        };
        if !options.axes {
            let right = bar(height - top - 10.0).unwrap_or(0.0).max(beside);
            let plot = Rect::from_ltrb(10.0, top, width - right, height - 10.0)
                .ok_or("Chart is too small for its legend")?;
            return Ok((plot, sizes));
        }
        let outward = (theme.tick_length.max(0.0) - 4.0).max(0.0) as f32;
        let mut bottom = (tick_height + label_height + 23.0 + AXIS_TITLE_GAP).max(52.0) + outward;
        if options.x_axis.rotation > 0.0 {
            // The view width is not known yet and only selects among ticks.
            let size = [width - 90.0, height - top - bottom].map(f64::from);
            let ticks = self.ticks(0, [domain[0], domain[1]], size);
            let runs: Vec<_> = ticks
                .labels
                .iter()
                .map(|t| self.font.run(t, tick_size))
                .collect();
            let label = self.rotated_height(&runs, tick_height);
            bottom += (label - tick_height).max(0.0).min(height * 0.4);
        }
        let size = [width - 90.0, height - top - bottom].map(f64::from);
        let ticks = self.ticks(1, [domain[2], domain[3]], size);
        let left = (label_height + widest(&ticks.labels).min(width * 0.4) + 28.0 + AXIS_TITLE_GAP)
            .max(68.0)
            + outward;
        let right = match bar(height - top - bottom) {
            Some(bar) if options.legend_position == LegendPosition::OutsideRight => {
                bar + beside - margin
            }
            Some(bar) => bar,
            None => beside,
        } + self.secondary_width(tick_size, label_height, height - top - bottom);
        let plot = Rect::from_ltrb(left, top, width - right, height - bottom)
            .ok_or("Chart is too small for axis labels")?;
        Ok((plot, sizes))
    }

    /// Room for the ticks and title of the right axis.
    fn secondary_width(&self, tick_size: f32, label_height: f32, height: f32) -> f32 {
        // The width must not change while panning, so it follows the home view.
        let Some([low, high]) = self.secondary else {
            return 0.0;
        };
        let settings = &self.options.y2_axis;
        let limits = settings.limits;
        let range = limits.map_or([low, high], |l| l.map(|v| settings.scale.transform(v)));
        let range = if range[0] == range[1] {
            widened(range)
        } else {
            range
        };
        let ticks = self.ticks(SECONDARY, range, [1.0, f64::from(height)]);
        let widths = ticks
            .labels
            .iter()
            .map(|text| self.font.run(text, tick_size).width());
        let title = if self.options.y2_label.is_empty() {
            0.0
        } else {
            label_height + 4.0
        };
        widths.fold(0.0_f32, f32::max) + title + 10.0
    }

    fn paint_frame(
        &self,
        target: &mut FrameTarget,
        view: Option<[f64; 4]>,
        scale: f32,
    ) -> Result<(), &'static str> {
        let options = &self.options;
        let theme = &options.theme;
        let ink = theme.ink;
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
        let space = self.space(plot, domain, scale);
        let geometry = space.geometry;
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
        let label_baseline = self.font.baseline_offset(label_size);
        let tick_box = (tick_height + 2.0).max(20.0);
        let device_transform = Transform::from_scale(scale, scale);

        if !options.title.is_empty() {
            let pixels = self.title_pixels();
            let run = self.font.run(&options.title, pixels);
            target.text(
                &self.font,
                &run,
                [
                    plot.left() + (plot.width() - run.width()) * 0.5,
                    (self.top_margin() * 0.5) + self.font.baseline_offset(pixels),
                ]
                .map(f64::from),
                ink,
                device_transform,
            );
        }

        if options.axes {
            self.draw_ticks(target, &space, tick_size, tick_box)?;
        }
        self.paint_layers(target, &space, tick_size, |order| order < 0)?;

        // Transformed zero is one on a logarithmic axis.
        if options.axes
            && options.zero_line
            && !self.has_field()
            && self.scales[1] != AxisScale::Log10
            && domain[2] < 0.0
            && domain[3] > 0.0
        {
            let [_, y] = position(domain[0], 0.0);
            target.stroke(
                &[f64::from(plot.left()), y, f64::from(plot.right()), y],
                ink,
                0.9,
                scale,
                None,
                None,
                options.antialias,
            )?;
        }

        self.draw_series(target, &space)?;
        self.paint_layers(target, &space, tick_size, |order| order >= 0)?;
        if options.axes {
            self.draw_frame(target, plot, scale)?;
        }
        let mut beside = plot.right();
        if self.secondary.is_some() && options.axes {
            beside += self.draw_secondary(target, &space, [tick_size, label_size, label_height])?;
        }
        if let Some(bar) = &self.colorbar {
            self.draw_colorbar(target, bar, plot, beside, [tick_size, label_size], scale)?;
        }

        if options.axes {
            let x_title = self.font.run(&options.x_label, label_size);
            let title_box = (label_height + 2.0).max(22.0);
            // Anchored at the page edge so rotated labels keep their room.
            let y = if options.x_axis.rotation > 0.0 {
                height - 4.0 - title_box * 0.5 + label_baseline
            } else {
                let outward = (theme.tick_length.max(0.0) - 4.0).max(0.0) as f32;
                plot.bottom()
                    + tick_box
                    + 8.0
                    + AXIS_TITLE_GAP
                    + (title_box * 0.5)
                    + label_baseline
                    + outward
            };
            target.text(
                &self.font,
                &x_title,
                [plot.left() + (plot.width() - x_title.width()) * 0.5, y].map(f64::from),
                ink,
                device_transform,
            );
            let x = ((label_height + 2.0) * 0.5 + 4.0).max(15.0);
            self.side_title(target, &options.y_label, x, plot, label_size, scale);
        }
        self.draw_legend(target, plot, domain, self.legend_pixels(), device_transform)?;
        Ok(())
    }

    fn has_field(&self) -> bool {
        let mut marks = self.layers.iter().flat_map(|layer| &layer.marks);
        marks.any(|mark| matches!(mark, Mark::Field(_)))
    }

    /// Text that reads upward, centered on the height of the plot at `x`.
    fn side_title(
        &self,
        target: &mut FrameTarget,
        text: &str,
        x: f32,
        plot: Rect,
        pixels: f32,
        scale: f32,
    ) {
        let run = self.font.run(text, pixels);
        target.text(
            &self.font,
            &run,
            [-run.width() * 0.5, self.font.baseline_offset(pixels)].map(f64::from),
            self.options.theme.ink,
            Transform::from_row(0.0, -1.0, 1.0, 0.0, x, plot.top() + plot.height() * 0.5)
                .post_scale(scale, scale),
        );
    }

    fn paint_layers(
        &self,
        target: &mut FrameTarget,
        space: &Space,
        tick_size: f32,
        wanted: impl Fn(i32) -> bool,
    ) -> Result<(), &'static str> {
        let mut layers: Vec<_> = self.layers.iter().filter(|l| wanted(l.order)).collect();
        layers.sort_by_key(|layer| layer.order);
        for layer in layers {
            Painter {
                space: self.layer_space(layer, space),
                font: &self.font,
                ink: self.options.theme.ink,
                text_size: tick_size,
                pixels_per_point: self.pixels_per_point(),
                target,
                simplify: self.options.simplify,
            }
            .layer(layer)?;
        }
        Ok(())
    }

    fn draw_ticks(
        &self,
        target: &mut FrameTarget,
        space: &Space,
        tick_size: f32,
        tick_box: f32,
    ) -> Result<(), &'static str> {
        let options = &self.options;
        let theme = &options.theme;
        let ink = theme.ink;
        let &Space {
            domain,
            geometry,
            plot,
            scale,
            ..
        } = space;
        let position = |x, y| mapped(x, y, domain, geometry);
        let [left, bottom] = [plot.left(), plot.bottom()].map(f64::from);
        let tick_baseline = self.font.baseline_offset(tick_size);
        let device_transform = Transform::from_scale(scale, scale);
        let size = [f64::from(plot.width()), f64::from(plot.height())];
        let slot = (size[0] / (domain[1] - domain[0])) as f32 - 6.0;
        let ranges = [[domain[0], domain[1]], [domain[2], domain[3]]];
        let length = theme.tick_length;
        let outward = length.max(0.0);
        let dash = (!theme.grid_dash.is_empty()).then_some(&theme.grid_dash[..]);
        let mut minor = [Vec::new(), Vec::new()];
        for axis in [1, 0] {
            let vertical = axis == 0;
            let categories = vertical && self.has_categories();
            let ticks = self.ticks(axis, ranges[axis], size);
            minor[axis] = ticks.minor;
            for (value, label) in ticks.major.into_iter().zip(ticks.labels) {
                let [x, y] = if vertical {
                    [position(value, domain[2])[0], bottom]
                } else {
                    [left, position(domain[0], value)[1]]
                };
                if options.grid && theme.grid[3] > 0 && !categories {
                    let (from, to) = grid_segment(plot, if vertical { x } else { y }, vertical);
                    target.stroke(
                        &[from[0], from[1], to[0], to[1]],
                        theme.grid,
                        1.0,
                        scale,
                        dash,
                        None,
                        options.antialias,
                    )?;
                }
                if length != 0.0 {
                    let (from, to) = if vertical {
                        ([x, y.min(y + length)], [x, y.max(y + length)])
                    } else {
                        ([x.min(x - length), y], [x.max(x - length), y])
                    };
                    target.stroke(
                        &[from[0], from[1], to[0], to[1]],
                        ink,
                        theme.frame_width,
                        scale,
                        None,
                        None,
                        options.antialias,
                    )?;
                }
                if vertical && options.x_axis.rotation > 0.0 {
                    target.place_text(
                        &self.font,
                        &label,
                        [x + 2.0, y + outward + 4.0],
                        tick_size,
                        ink,
                        [1.0, 0.0],
                        options.x_axis.rotation,
                        None,
                        scale,
                    );
                    continue;
                }
                let label = if categories {
                    self.ellipsize(&label, tick_size, slot)
                } else {
                    label
                };
                let run = self.font.run(&label, tick_size);
                let text = if vertical {
                    [
                        x - f64::from(run.width()) * 0.5,
                        y + outward + 1.0 + f64::from(tick_box) * 0.5 + f64::from(tick_baseline),
                    ]
                } else {
                    [
                        x - outward - 2.0 - f64::from(run.width()),
                        y + f64::from(tick_baseline),
                    ]
                };
                target.text(&self.font, &run, text, ink, device_transform);
            }
        }
        if !(options.grid && options.minor_grid) || theme.minor_grid[3] == 0 {
            return Ok(());
        }
        for (axis, values) in minor.into_iter().enumerate() {
            let vertical = axis == 0;
            for value in values {
                let [x, y] = if vertical {
                    position(value, domain[2])
                } else {
                    position(domain[0], value)
                };
                let (from, to) = grid_segment(plot, if vertical { x } else { y }, vertical);
                target.stroke(
                    &[from[0], from[1], to[0], to[1]],
                    theme.minor_grid,
                    0.6,
                    scale,
                    Some(&[1.0, 2.0]),
                    Some(plot),
                    options.antialias,
                )?;
            }
        }
        Ok(())
    }

    fn draw_frame(
        &self,
        target: &mut FrameTarget,
        plot: Rect,
        scale: f32,
    ) -> Result<(), &'static str> {
        let theme = &self.options.theme;
        let [l, t, r, b] = [plot.left(), plot.top(), plot.right(), plot.bottom()].map(f64::from);
        let closed = [l, t, r, t, r, b, l, b, l, t];
        let open = [[l, t, l, b], [l, b, r, b]];
        let lines: Vec<&[f64]> = match theme.frame {
            FrameStyle::Box => vec![&closed],
            FrameStyle::Open => open.iter().map(|line| &line[..]).collect(),
            FrameStyle::None => Vec::new(),
        };
        for line in lines {
            target.stroke(
                line,
                theme.ink,
                theme.frame_width,
                scale,
                None,
                None,
                self.options.antialias,
            )?;
        }
        Ok(())
    }

    /// Draw the right axis and return the room it takes beside the plot.
    fn draw_secondary(
        &self,
        target: &mut FrameTarget,
        space: &Space,
        [tick_size, label_size, label_height]: [f32; 3],
    ) -> Result<f32, &'static str> {
        let options = &self.options;
        let theme = &options.theme;
        let Some([low, high]) = self.secondary_domain(space.domain) else {
            return Ok(0.0);
        };
        let plot = space.plot;
        let size = [plot.width(), plot.height()].map(f64::from);
        let ticks = self.ticks(SECONDARY, [low, high], size);
        let right = f64::from(plot.right());
        let baseline = f64::from(self.font.baseline_offset(tick_size));
        let transform = Transform::from_scale(space.scale, space.scale);
        let mut stroke = |points: [f64; 4]| {
            target.stroke(
                &points,
                theme.ink,
                theme.frame_width,
                space.scale,
                None,
                None,
                options.antialias,
            )
        };
        let mut labels = Vec::new();
        for (value, label) in ticks.major.into_iter().zip(ticks.labels) {
            let mut t = (value - low) / (high - low);
            if options.y2_axis.invert {
                t = 1.0 - t;
            }
            let y = f64::from(plot.bottom()) - t * size[1];
            let end = right + theme.tick_length;
            if theme.tick_length != 0.0 {
                stroke([right.min(end), y, right.max(end), y])?;
            }
            labels.push((label, y));
        }
        if theme.frame == FrameStyle::Open {
            stroke([right, plot.top().into(), right, plot.bottom().into()])?;
        }
        for (label, y) in labels {
            let run = self.font.run(&label, tick_size);
            let at = [right + theme.tick_length.max(0.0) + 3.0, y + baseline];
            target.text(&self.font, &run, at, theme.ink, transform);
        }
        let width = self.secondary_width(tick_size, label_height, plot.height());
        if !options.y2_label.is_empty() {
            let x = plot.right() + width - label_height * 0.5 + 6.0;
            self.side_title(target, &options.y2_label, x, plot, label_size, space.scale);
        }
        Ok(width)
    }

    fn draw_series(&self, target: &mut FrameTarget, space: &Space) -> Result<(), &'static str> {
        let options = &self.options;
        let ink = options.theme.ink;
        let &Space {
            domain,
            geometry,
            plot,
            scale,
            ..
        } = space;
        let position = |x, y| mapped(x, y, domain, geometry);
        for series in self.series.iter().filter(|series| series.has_samples) {
            let [xs, ys] = series.columns();
            let color = series.data.color;
            let place = |x: f64, y: f64| space.place(x, y);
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
                        target.error_bars(&[error], space, ink, 1.2, scale, options)?;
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
                SeriesGeometry::Bar { .. } => ink,
                _ => color,
            };
            let error_width = f64::from(series.data.line_width).max(1.2);
            target.error_bars(
                &series.errors,
                space,
                error_color,
                error_width,
                scale,
                options,
            )?;
            if let Some((line_x, line_y, ordered)) = line {
                target.data_line(
                    line_x,
                    line_y,
                    space.line_view(series.data.color, series.data.line_width),
                    ordered && space.is_forward(),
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
        Ok(())
    }

    fn colorbar_ticks(&self, bar: &Colorbar, height: f32) -> Vec<f64> {
        let [low, high] = bar.limits;
        let height = f64::from(height.max(1.0));
        let (ticks, _) = main_grid_ticks(&self.grid, "y", low, high, height, height);
        ticks
    }

    fn draw_colorbar(
        &self,
        target: &mut FrameTarget,
        colorbar: &Colorbar,
        plot: Rect,
        beside: f32,
        [tick_size, label_size]: [f32; 2],
        scale: f32,
    ) -> Result<(), &'static str> {
        let ink = self.options.theme.ink;
        let mut left = beside + COLORBAR_GAP;
        if !self.options.axes && self.options.legend_position == LegendPosition::OutsideRight {
            left = plot.right() + COLORBAR_GAP;
        }
        let bar = Rect::from_xywh(left, plot.top(), COLORBAR_WIDTH, plot.height())
            .ok_or("Chart is too small for a color bar")?;
        for &([from, to], color) in &colorbar.steps {
            let height = (to - from) as f32 * bar.height();
            let top = bar.bottom() - to as f32 * bar.height();
            // Overlap the previous step to hide seams, but leave most of it.
            let bottom = (top + height + height.min(1.)).min(bar.bottom());
            if let Some(rect) = Rect::from_ltrb(bar.left(), top, bar.right(), bottom) {
                target.fill(&PathBuilder::from_rect(rect), color, bar, scale, false);
            }
        }
        let [low, high] = colorbar.limits;
        let baseline = self.font.baseline_offset(tick_size);
        let ticks = self.colorbar_ticks(colorbar, plot.height());
        let mut widest = 0.0_f32;
        for (&value, label) in ticks.iter().zip(tick_labels(&ticks)) {
            let fraction = ((value - low) / (high - low)) as f32;
            let y = f64::from(bar.bottom() - fraction * bar.height());
            let right = f64::from(bar.right());
            target.stroke(
                &[right, y, right + 4.0, y],
                ink,
                1.0,
                scale,
                None,
                None,
                self.options.antialias,
            )?;
            let run = self.font.run(&label, tick_size);
            widest = widest.max(run.width());
            target.text(
                &self.font,
                &run,
                [right + 7.0, y + f64::from(baseline)],
                ink,
                Transform::from_scale(scale, scale),
            );
        }
        if !self.options.colorbar_label.is_empty() {
            let x = bar.right() + 12.0 + widest + self.font.height(label_size) * 0.5;
            let text = &self.options.colorbar_label;
            self.side_title(target, text, x, plot, label_size, scale);
        }
        let [l, t, r, b] = [bar.left(), bar.top(), bar.right(), bar.bottom()].map(f64::from);
        target.stroke(
            &[l, t, r, t, r, b, l, b, l, t],
            ink,
            1.0,
            scale,
            None,
            None,
            self.options.antialias,
        )
    }

    /// The part of a bar from zero to `y` that lies inside the plot.
    fn bar_rect(
        &self,
        [x0, x1]: [f64; 2],
        y: f64,
        domain: [f64; 4],
        geometry: [f64; 4],
    ) -> Option<Rect> {
        let floor = |v: f64, low: f64| if v == f64::NEG_INFINITY { low } else { v };
        let place = |x: f64, y: f64| {
            let x = floor(self.scales[0].transform(x), domain[0]);
            let y = floor(self.scales[1].transform(y), domain[2]);
            mapped(x, y, domain, geometry)
        };
        let [left, zero] = place(x0, 0.);
        let [right, top] = place(x1, y);
        let side = |axis: usize| {
            let ends = [geometry[axis], geometry[axis] + geometry[axis + 2]];
            [ends[0].min(ends[1]) as f32, ends[0].max(ends[1]) as f32]
        };
        let ([l, r], [t, b]) = (side(0), side(1));
        Rect::from_ltrb(
            (left.min(right) as f32).max(l),
            (top.min(zero) as f32).max(t),
            (left.max(right) as f32).min(r),
            (top.max(zero) as f32).min(b),
        )
    }

    /// Name, text width and sample of each legend row.
    fn legend_rows(&self, pixels: f32) -> Vec<(&str, f32, Swatch)> {
        if self.options.legend_position == LegendPosition::Hidden {
            return Vec::new();
        }
        let series = self.series.iter().map(|series| {
            let color = series.data.color;
            let filled = matches!(
                series.geometry,
                SeriesGeometry::Bar { .. } | SeriesGeometry::Histogram { .. }
            );
            let line =
                series.data.show_line || matches!(series.geometry, SeriesGeometry::Fit { .. });
            let swatch = Swatch {
                line: (line && !filled).then(|| Pen::new(color, 2.0)),
                fill: filled.then(|| with_opacity(color, 0.8)),
                marker: series.data.marker.map(|marker| (marker, color)),
            };
            (series.data.legend.as_deref(), swatch)
        });
        let layers = self.layers.iter().map(|l| (l.name.as_deref(), l.swatch()));
        let named = series.chain(layers).filter_map(|(name, swatch)| {
            let name = name?;
            (!name.is_empty()).then(|| (name, self.font.run(name, pixels).width(), swatch))
        });
        named.collect()
    }

    /// Frame width, at most `limit`, and row height.
    fn legend_size(
        &self,
        rows: &[(&str, f32, Swatch)],
        pixels: f32,
        limit: f32,
    ) -> Option<[f32; 2]> {
        let label_width = rows.iter().map(|row| row.1).reduce(f32::max)?;
        let width = (LEGEND_SAMPLE_LENGTH + LEGEND_TEXT_GAP + label_width + 24.0)
            .min(limit)
            .max(1.0);
        let marker_height = rows
            .iter()
            .filter_map(|(_, _, swatch)| {
                let (marker, _) = swatch.marker?;
                Some(marker.path()?.bounds().height() + 2.0 * marker.outline_margin())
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
        let theme = &self.options.theme;
        let height = row * rows.len() as f32 + 8.0;
        let [x, y] = self.legend_origin(plot, domain, [width, height]);
        let scale = f64::from(device_transform.sx);
        match target {
            FrameTarget::Raster(image) => {
                if width <= 2.0 {
                    let path = rounded_rect(x, y, width, height);
                    image.fill_path(
                        &path,
                        &paint(theme.legend_background),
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
                        &paint(theme.legend_border),
                        &outline,
                        device_transform,
                        None,
                    );
                } else {
                    let colors = [theme.legend_background, theme.legend_border];
                    raster_legend_frame(image, [x, y, width, height].map(f64::from), scale, colors);
                }
            }
            FrameTarget::Vector(page) => {
                let path = rounded_rect(x, y, width, height);
                page.fill(path.clone(), theme.legend_background);
                page.stroke(path, theme.legend_border, StrokeStyle::new(1.0), None);
            }
        }
        let text_width = (width - 12.0 - LEGEND_SAMPLE_LENGTH - LEGEND_TEXT_GAP).max(10.0);
        for (index, (name, _, swatch)) in rows.into_iter().enumerate() {
            let row_top = y + 4.0 + index as f32 * row;
            let center = row_top + row * 0.5;
            let sample = [x + 6.0, x + 6.0 + LEGEND_SAMPLE_LENGTH];
            if let Some(color) = swatch.fill {
                if let Some(rect) =
                    Rect::from_xywh(sample[0], center - 3., LEGEND_SAMPLE_LENGTH, 6.)
                {
                    target.bar(rect, color, 1.0, scale as f32, true);
                }
            }
            if let Some(pen) = &swatch.line {
                let width = pen.width.min(5.0);
                match target {
                    FrameTarget::Raster(image) if pen.dash.is_none() => {
                        let [w, h] = [image.width() as i32, image.height() as i32];
                        axis_stroke(
                            image,
                            [sample[0], center, sample[1], center].map(|v| f64::from(v) * scale),
                            f64::from(width) * scale,
                            None,
                            [0, 0, w, h],
                            premultiply(pen.color),
                        );
                    }
                    FrameTarget::Vector(page) if pen.dash.is_none() => {
                        let mut path = PathBuilder::new();
                        path.move_to(sample[0], center);
                        path.line_to(sample[1], center);
                        if let Some(path) = path.finish() {
                            page.stroke(path, pen.color, StrokeStyle::new(width.into()), None);
                        }
                    }
                    _ => {
                        let mut path = PathBuilder::new();
                        path.move_to(sample[0], center);
                        path.line_to(sample[1], center);
                        let pen = Pen {
                            width,
                            ..pen.clone()
                        };
                        let page = Rect::from_xywh(
                            0.0,
                            0.0,
                            self.options.width as f32,
                            self.options.height as f32,
                        );
                        if let (Some(path), Some(page)) = (path.finish(), page) {
                            target.stroke_pen(path, &pen, page, scale as f32, true);
                        }
                    }
                }
            }
            if let Some((marker, color)) = swatch.marker {
                target.markers(
                    std::iter::once([x + 6.0 + LEGEND_SAMPLE_LENGTH * 0.5, center]),
                    &marker.path().ok_or("Invalid marker dimensions")?,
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
                theme.legend_text,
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
                let Some(mask) = clip_mask(image, path.bounds(), 0.0, clip, scale, antialias)
                else {
                    return;
                };
                let transform = Transform::from_scale(scale, scale);
                let mut brush = paint(color);
                brush.anti_alias = antialias;
                image.fill_path(path, &brush, FillRule::Winding, transform, mask.as_ref());
            }
            Self::Vector(page) => {
                if overlaps(path.bounds(), 0.0, clip) {
                    page.fill_clipped(path.clone(), color, Some(clip));
                }
            }
        }
    }

    /// Stroke a path given in logical pixels.
    pub(crate) fn stroke_pen(
        &mut self,
        path: Path,
        pen: &Pen,
        clip: Rect,
        scale: f32,
        antialias: bool,
    ) {
        let dash: Vec<f64> = pen.dash.clone().unwrap_or_default();
        match self {
            Self::Raster(image) => {
                let bounds = path.bounds();
                let Some(mask) = clip_mask(image, bounds, pen.width, clip, scale, antialias) else {
                    return;
                };
                let mut brush = paint(pen.color);
                brush.anti_alias = antialias;
                let lengths: Vec<_> = dash.iter().map(|v| *v as f32 * pen.width).collect();
                let stroke = Stroke {
                    width: pen.width,
                    line_join: LineJoin::Round,
                    dash: (!lengths.is_empty())
                        .then(|| tiny_skia::StrokeDash::new(lengths, 0.0))
                        .flatten(),
                    ..Stroke::default()
                };
                let transform = Transform::from_scale(scale, scale);
                image.stroke_path(&path, &brush, &stroke, transform, mask.as_ref());
            }
            Self::Vector(page) => {
                if overlaps(path.bounds(), pen.width, clip) {
                    let style = StrokeStyle {
                        width: f64::from(pen.width),
                        dash,
                        square: false,
                    };
                    page.stroke(path, pen.color, style, Some(clip));
                }
            }
        }
    }

    /// Lines of text around a logical pixel position.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn place_text(
        &mut self,
        font: &Font<'_>,
        text: &str,
        [x, y]: [f64; 2],
        pixels: f32,
        color: [u8; 4],
        [across, down]: [f32; 2],
        rotation: f32,
        background: Option<[u8; 4]>,
        scale: f32,
    ) {
        let runs: Vec<_> = text.lines().map(|line| font.run(line, pixels)).collect();
        let row = font.height(pixels);
        let height = row * runs.len() as f32;
        let width = runs.iter().map(GlyphRun::width).fold(0.0_f32, f32::max);
        let top = -height * down;
        let upright = rotation == 0.0;
        let place = if upright {
            Transform::from_scale(scale, scale)
        } else {
            Transform::from_rotate(-rotation)
                .post_translate(x as f32, y as f32)
                .post_scale(scale, scale)
        };
        let origin = if upright { [x, y] } else { [0.0; 2] };
        if let Some(fill) = background {
            let rect = Rect::from_xywh(
                origin[0] as f32 - width * across - 3.0,
                origin[1] as f32 + top - 1.0,
                width + 6.0,
                height + 2.0,
            );
            let logical = place.post_scale(scale.recip(), scale.recip());
            let path = rect.and_then(|r| PathBuilder::from_rect(r).transform(logical));
            if let (Some(path), Some(all)) = (path, Rect::from_ltrb(-1e6, -1e6, 1e6, 1e6)) {
                self.fill(&path, fill, all, scale, true);
            }
        }
        for (index, run) in runs.iter().enumerate() {
            let center = top + row * (index as f32 + 0.5) + font.baseline_offset(pixels);
            let baseline = [
                origin[0] - f64::from(run.width() * across),
                origin[1] + f64::from(center),
            ];
            self.text(font, run, baseline, color, place);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn error_bars(
        &mut self,
        errors: &[ErrorBar],
        space: &Space,
        color: [u8; 4],
        width: f64,
        scale: f32,
        options: &ChartOptions,
    ) -> Result<(), &'static str> {
        let &Space {
            domain,
            geometry,
            plot,
            ..
        } = space;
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
    pub(crate) fn markers(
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
                    page.text(path, color, run.label(baseline, transform));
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
                    let style = StrokeStyle {
                        width,
                        dash: dash.map_or_else(Vec::new, <[f64]>::to_vec),
                        square: true,
                    };
                    page.stroke(path, color, style, clip);
                }
                Ok(())
            }
        }
    }

    pub(crate) fn data_line(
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
                    page.stroke(
                        path,
                        view.color,
                        StrokeStyle::new(f64::from(view.width)),
                        Some(clip),
                    );
                }
                Ok(())
            }
        }
    }
}

fn with_opacity([r, g, b, a]: [u8; 4], opacity: f32) -> [u8; 4] {
    [r, g, b, (f32::from(a) * opacity).round() as u8]
}

/// Room around a single value.
fn widened([low, high]: [f64; 2]) -> [f64; 2] {
    let padding = low.abs().max(1.0) * 0.05;
    [low - padding, high + padding]
}

fn overlaps(bounds: Rect, margin: f32, clip: Rect) -> bool {
    bounds.right() + margin >= clip.left()
        && bounds.left() - margin <= clip.right()
        && bounds.bottom() + margin >= clip.top()
        && bounds.top() - margin <= clip.bottom()
}

/// `None` when nothing is visible. `Some(None)` when nothing needs clipping.
fn clip_mask(
    image: &Pixmap,
    bounds: Rect,
    margin: f32,
    clip: Rect,
    scale: f32,
    antialias: bool,
) -> Option<Option<Mask>> {
    if !overlaps(bounds, margin, clip) {
        return None;
    }
    let margin = margin + 1.0;
    if bounds.left() - margin >= clip.left()
        && bounds.right() + margin <= clip.right()
        && bounds.top() - margin >= clip.top()
        && bounds.bottom() + margin <= clip.bottom()
    {
        return Some(None);
    }
    let mut mask = Mask::new(image.width(), image.height())?;
    mask.fill_path(
        &PathBuilder::from_rect(clip),
        FillRule::Winding,
        antialias,
        Transform::from_scale(scale, scale),
    );
    Some(Some(mask))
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

    #[cfg(windows)]
    fn options_ink() -> [u8; 4] {
        Theme::default().ink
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
                outline: Some(options_ink()),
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
