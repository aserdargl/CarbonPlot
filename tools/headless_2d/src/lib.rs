//! Experimental Qt-free rasterization of a full-resolution CarbonPlot XY line.

mod axis;
mod chart;
mod field;
pub mod layer;
mod panels;
mod pick;
mod prepared;
pub mod ramps;
pub mod spec;
mod theme;
pub mod types;
pub mod viewport;
pub use axis::{parse_scale, si, AxisOptions, TickFormat};
pub use carbonplot_core::main_plot::AxisScale;
pub use field::{sample, FieldLayer, FieldOptions, FieldStyle};
pub use layer::{Label, Layer, Mark, Pen, Polygon};
pub use panels::Panels;
pub use pick::Pick;
pub use prepared::PreparedChart;
pub use theme::{FrameStyle, Theme};
mod chart_line;
mod glyph_coverage;
mod hairline;
mod markers;
mod markup;
mod text;
mod vector;

pub use chart::{Chart, ChartOptions, ChartSeries, LegendPosition};
pub use markers::{MarkerShape, MarkerStyle};

use carbonplot_core::paint::mapped;
use rayon::prelude::*;
use serde::Deserialize;
use std::{io, path::Path, sync::OnceLock};
use tiny_skia::{Color, PixmapMut};
use zeno::{Cap, Command, Join, Mask, Stroke};

/// CarbonPlot Sans, a subset of DejaVu Sans with Latin, Greek, Cyrillic and
/// common symbols. `assets/LICENSE_DEJAVU` holds its license.
pub const SANS: &[u8] = include_bytes!("../assets/CarbonPlotSans.ttf");

const TILE_WIDTH: usize = 64;
const MIN_PARALLEL_SAMPLES: usize = 100_000;
static RASTER_POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();

fn multiply_byte(value: u8, alpha: u8) -> u8 {
    let product = u16::from(value) * u16::from(alpha);
    ((product + (product >> 8) + 128) >> 8) as u8
}

fn premultiply([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    [
        multiply_byte(r, a),
        multiply_byte(g, a),
        multiply_byte(b, a),
        a,
    ]
}

fn premultiply_with_opacity([r, g, b, a]: [u8; 4], opacity: u16) -> [u8; 4] {
    let alpha = u32::from(a) * 257;
    let scale = |v: u32| ((((v * u32::from(opacity)) >> 8) + 128) / 257) as u8;
    let channel = |v: u8| scale((u32::from(v) * 257 * alpha + 32767) / 65535);
    [channel(r), channel(g), channel(b), scale(alpha)]
}

fn blend_pixel(pixel: &mut [u8], source: [u8; 4], coverage: u8) {
    let inverse = 255 - multiply_byte(source[3], coverage);
    for (dest, source) in pixel.iter_mut().zip(source) {
        *dest = multiply_byte(source, coverage) + multiply_byte(*dest, inverse);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Deserialize)]
pub struct LineView {
    pub domain: [f64; 4],
    /// Left, top, width, height in device pixels.
    pub plot: [f64; 4],
    pub clip: [f64; 4],
    pub color: [u8; 4],
    pub width: f32,
    pub miter_limit: f32,
    pub antialias: u8,
}

/// Retains and projects all samples that can contribute to the stroke.
/// Finite nondecreasing X is an explicit precondition when `ordered` is true.
pub fn draw_line(
    target: &mut PixmapMut<'_>,
    x: &[f64],
    y: &[f64],
    view: LineView,
    ordered: bool,
) -> Result<usize, &'static str> {
    draw_line_with_pool(target, x, y, view, ordered, line_pool(ordered, x.len()))
}

fn line_pool(ordered: bool, samples: usize) -> Option<&'static rayon::ThreadPool> {
    if ordered && samples >= MIN_PARALLEL_SAMPLES {
        RASTER_POOL
            .get_or_init(|| {
                let workers = std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(12);
                rayon::ThreadPoolBuilder::new()
                    .num_threads(workers)
                    .build()
                    .ok()
            })
            .as_ref()
    } else {
        None
    }
}

fn draw_line_with_pool(
    target: &mut PixmapMut<'_>,
    x: &[f64],
    y: &[f64],
    view: LineView,
    ordered: bool,
    pool: Option<&rayon::ThreadPool>,
) -> Result<usize, &'static str> {
    if x.len() != y.len() || !valid_view(&view) {
        return Err("Invalid series length or view");
    }
    let [left, top, width, height] = view.clip;
    let x0 = (left.round() as u32).min(target.width());
    let y0 = (top.round() as u32).min(target.height());
    let x1 = ((left + width).round() as u32).min(target.width());
    let y1 = ((top + height).round() as u32).min(target.height());
    if x1 <= x0 || y1 <= y0 {
        return Ok(0);
    }
    let range = if ordered {
        ordered_range(x, &view)
    } else {
        0..x.len()
    };

    let columns: Vec<_> = if ordered {
        (x0..x1)
            .step_by(TILE_WIDTH)
            .map(|start| (start, (start + TILE_WIDTH as u32).min(x1)))
            .collect()
    } else {
        vec![(x0, x1)]
    };
    let rasterize = |&(start, end): &(u32, u32)| {
        let mut tile_view = view;
        tile_view.clip = [
            f64::from(start),
            f64::from(y0),
            f64::from(end - start),
            f64::from(y1 - y0),
        ];
        let tile_range = if ordered {
            ordered_range(x, &tile_view)
        } else {
            range.clone()
        };
        raster_mask(&x[tile_range.clone()], &y[tile_range], tile_view)
    };
    let pool = pool.filter(|_| ordered && range.len() >= MIN_PARALLEL_SAMPLES);
    let masks: Result<Vec<_>, _> = if let Some(pool) = pool {
        pool.install(|| columns.par_iter().map(rasterize).collect())
    } else {
        columns.iter().map(rasterize).collect()
    };
    let stride = target.width() as usize * 4;
    let dest = &mut target.data_mut()[y0 as usize * stride..y1 as usize * stride];
    for ((start, end), mask) in columns.into_iter().zip(masks?) {
        composite_mask(dest, stride, start as usize..end as usize, &mask, view);
    }
    Ok(range.len())
}

fn raster_mask(x: &[f64], y: &[f64], view: LineView) -> Result<Vec<u8>, &'static str> {
    if view.width == 1.0 && view.antialias != 0 && view.color[3] == 255 {
        return hairline::rasterize(x, y, view);
    }
    let mut path = Vec::with_capacity(x.len());
    let mut connected = false;
    for (&x, &y) in x.iter().zip(y) {
        if !x.is_finite() || !y.is_finite() {
            connected = false;
            continue;
        }
        let [px, py] = mapped(x, y, view.domain, view.plot).map(|value| value as f32);
        if !(px.abs() <= 2_000_000.0 && py.abs() <= 2_000_000.0) {
            return Err("Sample projects outside representable raster coordinates");
        }
        if connected {
            path.push(Command::LineTo([px, py].into()));
        } else {
            path.push(Command::MoveTo([px, py].into()));
        }
        connected = true;
    }
    let mut stroke = Stroke::new(view.width);
    stroke
        .cap(Cap::Square)
        .join(Join::Bevel)
        .miter_limit(view.miter_limit);
    let [left, top, width, height] = view.clip;
    let (coverage, _) = Mask::new(path.as_slice())
        .size(width as u32, height as u32)
        .render_offset([-left as f32, -top as f32])
        .style(stroke)
        .render();
    Ok(coverage)
}

fn composite_mask(
    dest: &mut [u8],
    stride: usize,
    columns: std::ops::Range<usize>,
    coverage: &[u8],
    view: LineView,
) {
    for (coverage, row) in coverage
        .chunks_exact(columns.len())
        .zip(dest.chunks_exact_mut(stride))
    {
        let pixels = &mut row[columns.start * 4..columns.end * 4];
        for (&coverage, pixel) in coverage.iter().zip(pixels.as_chunks_mut::<4>().0) {
            let coverage = if view.antialias != 0 {
                coverage
            } else {
                u8::from(coverage >= 128) * 255
            };
            if coverage != 0 {
                let alpha = u16::from(coverage) * u16::from(view.color[3]) / 255;
                let inverse = 255 - alpha;
                for (channel, &source) in pixel[..3].iter_mut().zip(&view.color[..3]) {
                    *channel = ((u16::from(source) * alpha + u16::from(*channel) * inverse + 127)
                        / 255) as u8;
                }
                pixel[3] = (alpha + (u16::from(pixel[3]) * inverse + 127) / 255) as u8;
            }
        }
    }
}

fn valid_view(view: &LineView) -> bool {
    let [x_min, x_max, y_min, y_max] = view.domain;
    view.domain
        .iter()
        .chain(&view.plot)
        .chain(&view.clip)
        .all(|v| v.is_finite())
        && x_min < x_max
        && y_min < y_max
        && view.plot[2] > 0.0
        && view.plot[3] > 0.0
        && view.width.is_finite()
        && view.width > 0.0
        && view.miter_limit.is_finite()
        && view.miter_limit >= 1.0
}

fn ordered_range(x: &[f64], view: &LineView) -> std::ops::Range<usize> {
    let margin = (f64::from(view.width) * f64::from(view.miter_limit) * 2.0 + 4.0).max(8.0);
    let units_per_pixel =
        carbonplot_core::numeric::positive_span(view.domain[1] - view.domain[0], 1e-12)
            / view.plot[2];
    let left = view.domain[0] + (view.clip[0] - view.plot[0] - margin) * units_per_pixel;
    let right =
        view.domain[0] + (view.clip[0] + view.clip[2] - view.plot[0] + margin) * units_per_pixel;
    let start = x.partition_point(|&value| value < left).saturating_sub(1);
    let end = x
        .partition_point(|&value| value <= right)
        .saturating_add(1)
        .min(x.len());
    start..end
}

/// Writes straight RGBA with fast lossless compression.
pub fn encode_png(
    path: &Path,
    rgba: &[u8],
    width: u32,
    height: u32,
    dots_per_meter: u32,
    premultiplied: bool,
) -> io::Result<()> {
    let size = [width, height];
    let open = || Ok(io::BufWriter::new(std::fs::File::create(path)?));
    write_png(open, rgba, size, dots_per_meter, premultiplied, true)
}

/// [`encode_png`] without compression, matching the Qt benchmark baseline.
pub fn encode_png_uncompressed(
    path: &Path,
    rgba: &[u8],
    width: u32,
    height: u32,
    dots_per_meter: u32,
    premultiplied: bool,
) -> io::Result<()> {
    let size = [width, height];
    let open = || Ok(io::BufWriter::new(std::fs::File::create(path)?));
    write_png(open, rgba, size, dots_per_meter, premultiplied, false)
}

/// [`encode_png`] into any writer.
pub fn encode_png_to(
    output: &mut impl io::Write,
    rgba: &[u8],
    size: [u32; 2],
    dots_per_meter: u32,
    premultiplied: bool,
) -> io::Result<()> {
    write_png(
        || Ok(output),
        rgba,
        size,
        dots_per_meter,
        premultiplied,
        true,
    )
}

fn write_png<W: io::Write>(
    open: impl FnOnce() -> io::Result<W>,
    rgba: &[u8],
    [width, height]: [u32; 2],
    dots_per_meter: u32,
    premultiplied: bool,
    compress: bool,
) -> io::Result<()> {
    let expected_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if expected_bytes != Some(rgba.len()) || width == 0 || height == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid PNG buffer",
        ));
    }
    let mut pixels = Vec::new();
    let mut color = png::ColorType::Rgba;
    if !premultiplied {
        // Other callers keep their exact layout.
    } else if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255) {
        // Charts are opaque. Three channels are smaller and faster to pack.
        color = png::ColorType::Rgb;
        pixels = vec![0; rgba.len() / 4 * 3];
        let sources = rgba.as_chunks::<4>().0.iter();
        for (target, source) in pixels.as_chunks_mut::<3>().0.iter_mut().zip(sources) {
            target.copy_from_slice(&source[..3]);
        }
    } else {
        pixels.extend_from_slice(rgba);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            if (1..255).contains(&alpha) {
                for channel in &mut pixel[..3] {
                    *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
    }

    let mut output = open()?;
    let mut encoder = png::Encoder::new(&mut output, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(if compress {
        png::Compression::Fast
    } else {
        png::Compression::NoCompression
    });
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: dots_per_meter,
        yppu: dots_per_meter,
        unit: png::Unit::Meter,
    }));
    let mut writer = encoder.write_header()?;
    writer.write_image_data(if pixels.is_empty() { rgba } else { &pixels })?;
    writer.finish()?;
    output.flush()
}

/// Benchmark bridge only.
///
/// # Safety
/// Buffers must be valid, aligned, and live for the call. The pixel buffer
/// must be uniquely writable and disjoint from the other inputs.
#[no_mangle]
pub unsafe extern "C" fn carbonplot_probe_line(
    pixels: *mut u8,
    pixel_count: usize,
    width: u32,
    height: u32,
    x: *const f64,
    y: *const f64,
    count: usize,
    view: *const LineView,
    ordered: u8,
) -> isize {
    if pixels.is_null() || x.is_null() || y.is_null() || view.is_null() {
        return -1;
    }
    let target = std::slice::from_raw_parts_mut(pixels, pixel_count);
    let Some(mut target) = PixmapMut::from_bytes(target, width, height) else {
        return -1;
    };
    target.fill(Color::TRANSPARENT);
    draw_line(
        &mut target,
        std::slice::from_raw_parts(x, count),
        std::slice::from_raw_parts(y, count),
        *view,
        ordered != 0,
    )
    .map_or(-1, |count| count as isize)
}

/// Benchmark bridge only.
///
/// # Safety
/// Both input buffers must be readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn carbonplot_probe_png(
    rgba: *const u8,
    len: usize,
    width: u32,
    height: u32,
    dots_per_meter: u32,
    path: *const u8,
    path_len: usize,
) -> u8 {
    if rgba.is_null() || path.is_null() {
        return 0;
    }
    let Ok(path) = std::str::from_utf8(std::slice::from_raw_parts(path, path_len)) else {
        return 0;
    };
    u8::from(
        encode_png(
            Path::new(path),
            std::slice::from_raw_parts(rgba, len),
            width,
            height,
            dots_per_meter,
            false,
        )
        .is_ok(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    #[test]
    fn ordered_clip_matches_full_stroke_and_keeps_the_gap() {
        let x: Vec<_> = (-100..=100).map(f64::from).collect();
        let mut y = vec![0.0; x.len()];
        y[98..103].fill(f64::NAN);
        let view = LineView {
            domain: [-10., 10., -1., 1.],
            plot: [8., 8., 40., 20.],
            clip: [8., 8., 40., 20.],
            color: [37, 99, 235, 255],
            width: 1.0,
            miter_limit: 2.0,
            antialias: 1,
        };
        let mut ordered = Pixmap::new(56, 36).unwrap();
        let mut full = ordered.clone();
        let inspected = draw_line(&mut ordered.as_mut(), &x, &y, view, true).unwrap();
        assert!(inspected < x.len());
        draw_line(&mut full.as_mut(), &x, &y, view, false).unwrap();
        assert_eq!(ordered.data(), full.data());
        assert!(ordered.pixel(13, 17).unwrap().alpha() > 0);
        assert_eq!(ordered.pixel(28, 17).unwrap().alpha(), 0);
        assert_eq!(ordered.pixel(4, 17).unwrap().alpha(), 0);
    }

    #[test]
    fn rendering_is_identical_at_one_two_and_four_workers() {
        let x: Vec<_> = (0..200_000).map(|i| f64::from(i) / 2_000.0).collect();
        let y: Vec<_> = x.iter().map(|value| value.sin()).collect();
        let view = LineView {
            domain: [1., 99., -1.2, 1.2],
            plot: [8., 8., 200., 90.],
            clip: [8., 8., 200., 90.],
            color: [37, 99, 235, 255],
            width: 1.,
            miter_limit: 2.,
            antialias: 1,
        };
        let mut serial = Pixmap::new(220, 104).unwrap();
        draw_line_with_pool(&mut serial.as_mut(), &x, &y, view, true, None).unwrap();
        for workers in [1, 2, 4] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap();
            let mut parallel = Pixmap::new(220, 104).unwrap();
            draw_line_with_pool(&mut parallel.as_mut(), &x, &y, view, true, Some(&pool)).unwrap();
            assert_eq!(parallel.data(), serial.data(), "{workers} workers");
        }
    }
}
