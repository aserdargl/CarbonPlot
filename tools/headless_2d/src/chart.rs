use super::{
    blend_pixel,
    chart_line::draw_chart_line,
    premultiply, premultiply_with_opacity,
    text::{paint, Font, GlyphRun},
    vector::VectorPage,
    LineView, MarkerStyle,
};
use carbonplot_core::{
    axes::{main_grid_ticks, main_tick_label},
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
    ordered: bool,
    has_samples: bool,
    marker_path: Option<Path>,
}

/// A linear XY chart with one coordinate system for all retained series.
pub struct Chart<'a> {
    series: Vec<RetainedSeries<'a>>,
    auto: [f64; 4],
    options: ChartOptions,
    font: Font<'a>,
    grid: Value,
}

impl<'a> Chart<'a> {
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
            });
        }
        let mut auto = auto.ok_or("Chart needs at least one finite XY sample")?;
        for axis in auto.chunks_exact_mut(2) {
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

    fn vector_page(&self, view: Option<[f64; 4]>) -> io::Result<VectorPage> {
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
        let (y_ticks, _) = main_grid_ticks(
            &self.grid,
            "y",
            domain[2],
            domain[3],
            f64::from(width - 90.0),
            f64::from(height - top - bottom),
        );
        let tick_width = y_ticks
            .iter()
            .map(|&v| self.font.run(&main_tick_label(v, 0, 0), tick_size).width())
            .fold(0.0_f32, f32::max);
        let left = (label_height + tick_width + 28.0 + AXIS_TITLE_GAP).max(68.0);
        let plot = Rect::from_ltrb(left, top, width - 22.0, height - bottom)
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

        for (axis, start) in [("y", 2), ("x", 0)] {
            let (major, _) = main_grid_ticks(
                &self.grid,
                axis,
                domain[start],
                domain[start + 1],
                geometry[2],
                geometry[3],
            );
            let vertical = axis == "x";
            for value in major {
                let [x, y] = if vertical {
                    position(value, domain[2])
                } else {
                    position(domain[0], value)
                };
                if options.grid {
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
                let run = self.font.run(&main_tick_label(value, 0, 0), tick_size);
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
            for (axis, start) in [("x", 0), ("y", 2)] {
                let (_, minor) = main_grid_ticks(
                    &self.grid,
                    axis,
                    domain[start],
                    domain[start + 1],
                    geometry[2],
                    geometry[3],
                );
                let vertical = axis == "x";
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

        if domain[2] < 0.0 && domain[3] > 0.0 {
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
            if series.data.show_line {
                target.data_line(
                    series.data.x,
                    series.data.y,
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
                    series.ordered,
                    f64::from(scale),
                )?;
            }
            if let (Some(marker), Some(path)) = (series.data.marker, &series.marker_path) {
                let points = series
                    .data
                    .x
                    .iter()
                    .zip(series.data.y)
                    .filter_map(|(&x, &y)| {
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
        self.draw_legend(target, plot, label_size, device_transform)?;
        Ok(())
    }

    fn draw_legend(
        &self,
        target: &mut FrameTarget,
        plot: Rect,
        pixels: f32,
        device_transform: Transform,
    ) -> Result<(), &'static str> {
        let rows: Vec<_> = self
            .series
            .iter()
            .filter_map(|series| {
                let name = series
                    .data
                    .legend
                    .as_deref()
                    .filter(|name| !name.is_empty())?;
                Some((name, self.font.run(name, pixels).width(), series))
            })
            .collect();
        if rows.is_empty() {
            return Ok(());
        }
        let label_width = rows.iter().map(|row| row.1).fold(0.0_f32, f32::max);
        let width = (LEGEND_SAMPLE_LENGTH + LEGEND_TEXT_GAP + label_width + 24.0)
            .min(plot.width() - 10.0)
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
        let height = row * rows.len() as f32 + 8.0;
        let x = plot.right() - width - 8.0;
        let y = plot.top() + 8.0;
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
        for (index, (name, name_width, series)) in rows.into_iter().enumerate() {
            let row_top = y + 4.0 + index as f32 * row;
            let center = row_top + row * 0.5;
            let color = series.data.color;
            if series.data.show_line {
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
            let mut display = name.to_owned();
            if name_width > text_width {
                display.clear();
                display.push('…');
                let mut prefix_length = 0;
                for character in name.chars() {
                    display.insert(prefix_length, character);
                    if self.font.run(&display, pixels).width() > text_width {
                        display.remove(prefix_length);
                        break;
                    }
                    prefix_length += character.len_utf8();
                }
            }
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

fn rect_bounds(rect: Rect) -> [f64; 4] {
    [rect.left(), rect.top(), rect.width(), rect.height()].map(f64::from)
}

enum FrameTarget {
    Raster(Pixmap),
    Vector(VectorPage),
}

impl FrameTarget {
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
                for [x, y] in points {
                    let placement = Transform::from_translate(x, y);
                    let placed = path
                        .clone()
                        .transform(placement)
                        .ok_or("Invalid marker location")?;
                    if let Some(outline) = style.outline {
                        page.fill_clipped(placed.clone(), color, clip);
                        page.stroke(placed, outline, f64::from(style.outline_width), None, clip);
                    } else {
                        page.fill_clipped(placed, color, clip);
                    }
                }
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
    fn stroke(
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
                for point in points[2..].chunks_exact(2) {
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

#[allow(clippy::too_many_arguments)]
fn raster_stroke(
    target: &mut Pixmap,
    points: &[f64],
    color: [u8; 4],
    width: f64,
    scale: f32,
    dash: Option<&[f64]>,
    logical_clip: Option<Rect>,
    antialias: bool,
) -> Result<(), &'static str> {
    if !antialias {
        let mut path = PathBuilder::new();
        path.move_to(points[0] as f32, points[1] as f32);
        for point in points[2..].chunks_exact(2) {
            path.line_to(point[0] as f32, point[1] as f32);
        }
        if points[..2] == points[points.len() - 2..] {
            path.close();
        }
        if let Some(path) = path.finish() {
            let mut paint = paint(color);
            paint.anti_alias = false;
            let stroke = Stroke {
                width: width as f32,
                line_cap: LineCap::Square,
                dash: dash.and_then(|values| {
                    tiny_skia::StrokeDash::new(
                        values.iter().map(|v| (v * width) as f32).collect(),
                        0.0,
                    )
                }),
                ..Stroke::default()
            };
            target.stroke_path(
                &path,
                &paint,
                &stroke,
                Transform::from_scale(scale, scale),
                None,
            );
        }
        return Ok(());
    }
    let extent = [target.width() as i32, target.height() as i32];
    let mut clip = logical_clip.map_or([0, 0, extent[0], extent[1]], |r| {
        [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * scale).round() as i32)
    });
    // Keep coverage storage local to the stroke. The rasterizer still sees
    // the full device so the dash phase and clipping lattice do not change.
    let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for point in points.chunks_exact(2) {
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    let scale = f64::from(scale);
    let padding = width * scale + 2.0;
    for axis in 0..2 {
        clip[axis] = clip[axis].max((low[axis] * scale - padding).floor() as i32);
        clip[axis + 2] = clip[axis + 2].min((high[axis] * scale + padding).ceil() as i32);
    }
    if clip[0] >= clip[2] || clip[1] >= clip[3] {
        return Ok(());
    }
    let failure = "Could not rasterize chart stroke";
    if width * scale > 1.0 && points.len() == 4 {
        let [x0, y0, x1, y1] = [points[0], points[1], points[2], points[3]].map(|v| v * scale);
        axis_stroke(
            target,
            [x0, y0, x1, y1],
            width * scale,
            dash,
            clip,
            premultiply(color),
        );
        return Ok(());
    }
    let mut image = RasterImage::new(target.data_mut(), extent, clip).ok_or(failure)?;
    if width * scale <= 1.0 {
        let color = premultiply_with_opacity(color, (width * scale * 256.0) as u16);
        return image
            .draw_cosmetic(
                &[points],
                [scale, 0.0],
                extent,
                0,
                true,
                color,
                256,
                dash.map(|pattern| (pattern, 0.0)),
            )
            .ok_or(failure);
    }
    let stroke = RasterStroke {
        cap: RasterCap::Square,
        join: RasterJoin::Bevel,
        width,
        miter_limit: 2.0,
    };
    let outline = polyline_outline([points], stroke, false).ok_or(failure)?;
    raster_polyline(
        &mut image,
        &outline,
        extent,
        clip,
        [scale, 0.0],
        premultiply(color),
        0,
    )
    .ok_or(failure)
}

/// Wide horizontal and vertical lines use area coverage on a 16.16 grid.
/// Each dash is blended independently because square ends can touch.
fn axis_stroke(
    target: &mut Pixmap,
    [x0, y0, x1, y1]: [f64; 4],
    width: f64,
    dash: Option<&[f64]>,
    clip: [i32; 4],
    color: [u8; 4],
) {
    let horizontal = y0 == y1;
    let (minor, mut start, end) = if horizontal {
        (y0, x0, x1)
    } else {
        (x0, y0, y1)
    };
    debug_assert!(horizontal || x0 == x1);
    if start >= end {
        return;
    }
    let mut emit = |start: f64, end: f64| {
        let half = (0.5 * (width / (end - start))) * (end - start);
        let along = [start - half, end + half];
        let across = [minor - width * 0.5, minor + width * 0.5];
        let (x, y) = if horizontal {
            (along, across)
        } else {
            (across, along)
        };
        blend_rectangle(target, x, y, clip, color);
    };
    if let Some(pattern) = dash {
        let mut remaining = end - start;
        for (index, length) in pattern.iter().cycle().enumerate() {
            let length = length * width;
            let next = if length >= remaining {
                end
            } else {
                start + length
            };
            if index % 2 == 0 && next > start {
                emit(start, next);
            }
            if next >= end || next == start {
                break;
            }
            start = next;
            remaining -= length;
        }
    } else {
        emit(start, end);
    }
}

fn blend_rectangle(target: &mut Pixmap, x: [f64; 2], y: [f64; 2], clip: [i32; 4], color: [u8; 4]) {
    let bounded = |[lo, hi]: [f64; 2], first, past| {
        let lo = lo.clamp(f64::from(first), f64::from(past));
        let hi = hi.clamp(f64::from(first), f64::from(past));
        [(lo * 65536.0) as i64, (hi * 65536.0) as i64]
    };
    let [l, r] = bounded(x, clip[0], clip[2]);
    let [t, b] = bounded(y, clip[1], clip[3]);
    if l >> 10 == r >> 10 || t >> 10 == b >> 10 {
        return;
    }
    let stride = target.width() as usize * 4;
    let pixels = target.data_mut();
    for y in (t >> 16)..((b + 65535) >> 16) {
        let coverage_y = (b.min((y + 1) << 16) - t.max(y << 16)) as u64;
        for x in (l >> 16)..((r + 65535) >> 16) {
            let coverage_x = (r.min((x + 1) << 16) - l.max(x << 16)) as u64;
            let coverage = ((coverage_x * coverage_y * 255) >> 32) as u8;
            let offset = y as usize * stride + x as usize * 4;
            blend_pixel(&mut pixels[offset..offset + 4], color, coverage);
        }
    }
}

fn rounded_rect(x: f32, y: f32, width: f32, height: f32) -> Path {
    let radius: f32 = 4.0;
    let k = radius * 0.552_284_8;
    let right = x + width;
    let bottom = y + height;
    let mut path = PathBuilder::new();
    path.move_to(x + radius, y);
    path.line_to(right - radius, y);
    path.cubic_to(
        right - radius + k,
        y,
        right,
        y + radius - k,
        right,
        y + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - radius + k,
        right - radius + k,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(x + radius, bottom);
    path.cubic_to(
        x + radius - k,
        bottom,
        x,
        bottom - radius + k,
        x,
        bottom - radius,
    );
    path.line_to(x, y + radius);
    path.cubic_to(x, y + radius - k, x + radius - k, y, x + radius, y);
    path.close();
    path.finish().expect("valid legend rectangle")
}

fn raster_legend_frame(target: &mut Pixmap, [x, y, width, height]: [f64; 4], scale: f64) {
    let extent = [target.width() as i32, target.height() as i32];
    let [l, t, r, b] = [x, y, x + width, y + height];
    let padding = (0.5 * scale).ceil() as i32 + 1;
    let clip = [
        ((l * scale).floor() as i32 - padding).max(0),
        ((t * scale).floor() as i32 - padding).max(0),
        ((r * scale).ceil() as i32 + padding).min(extent[0]),
        ((b * scale).ceil() as i32 + padding).min(extent[1]),
    ];
    let Some(mut image) = RasterImage::new(target.data_mut(), extent, clip) else {
        return;
    };
    let outline = |padding: f64, reverse: bool| {
        let base_radius = 4.0_f64.min(width * 0.5);
        let radius = base_radius + padding;
        let [left, top, right, bottom] = [l - padding, t - padding, r + padding, b + padding];
        let [x0, x1, y0, y1] = [left + radius, right - radius, top + radius, bottom - radius];
        // Offset the corner's control polygon. A quarter-circle's two
        // control vertices travel along the 45-degree angle bisectors.
        let k = base_radius * 0.552_284_749_8 + padding * (std::f64::consts::SQRT_2 - 1.0);
        [
            (0, [left, y0]),
            (2, [left, y0 - k]),
            (3, [x0 - k, top]),
            (3, [x0, top]),
            (1, [x1, top]),
            (2, [x1 + k, top]),
            (3, [right, y0 - k]),
            (3, [right, y0]),
            (1, [right, y1]),
            (2, [right, y1 + k]),
            (3, [x1 + k, bottom]),
            (3, [x1, bottom]),
            (1, [x0, bottom]),
            (2, [x0 - k, bottom]),
            (3, [left, y1 + k]),
            (3, [left, y1]),
        ]
        .map(|(kind, [x, y])| (kind, [if reverse { l + r - x } else { x }, y]))
    };
    let _ = raster_elements(
        &mut image,
        outline(0.0, false).into_iter(),
        extent,
        clip,
        scale,
        0.0,
        premultiply(LEGEND_BACKGROUND),
    );
    if scale <= 1.0 {
        let path = outline(0.0, false);
        let mut points = vec![path[0].1];
        for segment in path[1..].chunks_exact(4) {
            let start = *points.last().unwrap();
            append_cosmetic_curve(
                [start, segment[0].1, segment[1].1, segment[2].1],
                6,
                &mut points,
            );
            points.push(segment[3].1);
        }
        let last = &path[path.len() - 3..];
        let start = *points.last().unwrap();
        append_cosmetic_curve([start, last[0].1, last[1].1, last[2].1], 6, &mut points);
        points.push(path[0].1);
        let points = points.into_iter().flatten().collect::<Vec<_>>();
        let _ = image.draw_cosmetic(
            &[&points],
            [scale, 0.0],
            extent,
            0,
            false,
            premultiply_with_opacity(LEGEND_BORDER, (scale * 256.0) as u16),
            256,
            None,
        );
    } else {
        let _ = raster_elements(
            &mut image,
            outline(0.5, false).into_iter().chain(outline(-0.5, true)),
            extent,
            clip,
            scale,
            0.0,
            premultiply(LEGEND_BORDER),
        );
    }
}

fn append_cosmetic_curve([a, b, c, d]: [[f64; 2]; 4], depth: u8, points: &mut Vec<[f64; 2]>) {
    let [dx, dy] = [a[0] - d[0], a[1] - d[1]];
    let threshold = 0.25 * (dx.abs() + dy.abs());
    let deviation = |p: [f64; 2]| (dx * (d[1] - p[1]) - dy * (d[0] - p[0])).abs();
    if depth == 0 || (deviation(b) < threshold && deviation(c) < threshold) {
        points.push(d);
        return;
    }
    let middle = |p: [f64; 2], q: [f64; 2]| [0, 1].map(|i| 0.5 * (p[i] + q[i]));
    let ab = middle(a, b);
    let bc = middle(b, c);
    let cd = middle(c, d);
    let left = middle(ab, bc);
    let right = middle(bc, cd);
    let split = middle(left, right);
    append_cosmetic_curve([a, ab, left, split], depth - 1, points);
    append_cosmetic_curve([split, right, cd, d], depth - 1, points);
}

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
                    .chunks_exact(4)
                    .filter(|pixel| *pixel == color)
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
        assert_eq!(fills.len(), 3);
        assert_eq!(
            fills
                .iter()
                .filter(|line| line.contains("clip-path="))
                .count(),
            2
        );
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
