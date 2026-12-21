use super::{draw_line, line_pool, premultiply, LineView, TILE_WIDTH};
use carbonplot_core::paint::{
    hairline::RasterImage,
    mapped,
    ordered_strokes::{paint as paint_ordered, OrderedStroke, Samples, View},
    polyline_outline::{polyline_outline, Cap, Join, Stroke},
    wide_stroke::raster_polyline,
};
use rayon::prelude::*;
use tiny_skia::Pixmap;

const GUTTER: i32 = 4;
const RASTER_ERROR: &str = "Could not rasterize the chart series";

/// Paint onto the actual background so overlapping segments retain their
/// per-segment rounding and composition at each device pixel.
pub(super) fn draw_chart_line(
    target: &mut Pixmap,
    x: &[f64],
    y: &[f64],
    view: LineView,
    ordered: bool,
    scale: f64,
) -> Result<(), &'static str> {
    let device_width = f64::from(view.width) * scale;
    let supports_native = view.antialias != 0
        && (device_width > 1.0 || (device_width == 1.0 && view.color[3] == 255));
    if supports_native && ordered && x.len() >= 100_000 {
        let extent = [target.width() as i32, target.height() as i32];
        let [l, t, w, h] = view.clip;
        let edge = |value: f64, max: i32| ((value * scale).round() as i32).clamp(0, max);
        let clip = [
            edge(l, extent[0]),
            edge(t, extent[1]),
            edge(l + w, extent[0]),
            edge(t + h, extent[1]),
        ];
        let pen = OrderedStroke {
            samples: Samples::Columns(x, y),
            color: premultiply(view.color),
            width: f64::from(view.width),
            margin: (f64::from(view.width) * f64::from(view.miter_limit) * 2.0 + 4.0).max(8.0),
        };
        if paint_ordered(
            target.data_mut(),
            View {
                extent,
                clip,
                domain: view.domain,
                plot: view.plot,
                scale,
            },
            &[pen],
        )
        .is_some()
        {
            return Ok(());
        }
    }
    if supports_native
        && draw_chart_line_with_pool(
            target,
            x,
            y,
            view,
            ordered,
            scale,
            line_pool(ordered, x.len()),
        )
        .is_ok()
    {
        return Ok(());
    }
    // The native rasterizer enforces bounded coverage storage. Preserve the
    // existing renderer for surfaces or stroke styles outside those bounds.
    let mut device_view = view;
    device_view.plot = view.plot.map(|value| value * scale);
    device_view.clip = view.clip.map(|value| value * scale);
    device_view.width = device_width as f32;
    draw_line(&mut target.as_mut(), x, y, device_view, ordered).map(|_| ())
}

fn draw_chart_line_with_pool(
    target: &mut Pixmap,
    x: &[f64],
    y: &[f64],
    view: LineView,
    ordered: bool,
    scale: f64,
    pool: Option<&rayon::ThreadPool>,
) -> Result<(), &'static str> {
    let device_width = f64::from(view.width) * scale;
    let [width, height] = [target.width() as i32, target.height() as i32];
    let [left, top, span_x, span_y] = view.clip;
    let project_edge = |value: f64| (value * scale).round() as i32;
    let [x0, y0, x1, y1] = [
        project_edge(left).clamp(0, width),
        project_edge(top).clamp(0, height),
        project_edge(left + span_x).clamp(0, width),
        project_edge(top + span_y).clamp(0, height),
    ];
    if x0 >= x1 || y0 >= y1 {
        return Ok(());
    }
    let first = if ordered {
        x0 / TILE_WIDTH as i32 * TILE_WIDTH as i32
    } else {
        x0
    };
    let step = if ordered {
        TILE_WIDTH
    } else {
        (x1 - x0) as usize
    };
    let columns: Vec<_> = (first..x1).step_by(step).collect();
    let background = target.data();
    let stride = width as usize * 4;
    let margin = (f64::from(view.width) * f64::from(view.miter_limit) * 2.0 + 4.0).max(8.0);
    let render = |&start: &i32| {
        let end = (start + step as i32).min(width);
        let outer_left = if ordered { (start - GUTTER).max(0) } else { 0 };
        let outer_right = if ordered {
            (end + GUTTER).min(width)
        } else {
            width
        };
        let local_width = outer_right - outer_left;
        let clip = [x0.max(start) - outer_left, y0, x1.min(end) - outer_left, y1];
        let extent = [local_width, height];
        let row_stride = local_width as usize * 4;
        let mut pixels = Vec::with_capacity(row_stride * height as usize);
        for row in background.chunks_exact(stride) {
            pixels.extend_from_slice(&row[outer_left as usize * 4..outer_right as usize * 4]);
        }

        let range = if ordered {
            let plot_x = |x| mapped(x, view.domain[2], view.domain, view.plot)[0];
            let low = f64::from(start) / scale - margin;
            let high = f64::from(end) / scale + margin;
            let first = x
                .partition_point(|&value| plot_x(value) < low)
                .saturating_sub(1);
            let past = (x.partition_point(|&value| plot_x(value) <= high) + 1).min(x.len());
            first..past
        } else {
            0..x.len()
        };
        let mut runs = Vec::new();
        let mut run = Vec::with_capacity(range.len() * 2);
        for (&x, &y) in x[range.clone()].iter().zip(&y[range]) {
            if x.is_finite() && y.is_finite() {
                let point = mapped(x, y, view.domain, view.plot);
                if !point.iter().all(|coordinate| coordinate.abs() <= 1e100) {
                    return Err(RASTER_ERROR);
                }
                run.extend(point);
            } else if !run.is_empty() {
                runs.push(std::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            runs.push(run);
        }
        let mut image = RasterImage::new(&mut pixels, extent, clip).ok_or(RASTER_ERROR)?;
        if device_width == 1.0 && view.color[3] == 255 && scale == 1.0 {
            let [r, g, b, _] = view.color;
            for run in &runs {
                let points = run
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|point| [point[0] - f64::from(outer_left), point[1]]);
                image.draw(points, true, [b, g, r]);
            }
        } else if device_width <= 1.0 {
            let runs = runs.iter().map(Vec::as_slice).collect::<Vec<_>>();
            image
                .draw_cosmetic(
                    &runs,
                    [scale, -f64::from(outer_left)],
                    extent,
                    0,
                    true,
                    premultiply(view.color),
                    256,
                    None,
                )
                .ok_or(RASTER_ERROR)?;
        } else {
            let outline = polyline_outline(
                runs.iter().map(Vec::as_slice),
                Stroke {
                    cap: Cap::Square,
                    join: Join::Bevel,
                    width: f64::from(view.width),
                    miter_limit: f64::from(view.miter_limit),
                },
                runs.len() == 1 && ordered,
            )
            .ok_or(RASTER_ERROR)?;
            raster_polyline(
                &mut image,
                &outline,
                extent,
                clip,
                [scale, -f64::from(outer_left)],
                premultiply(view.color),
                0,
            )
            .ok_or(RASTER_ERROR)?;
        }
        Ok::<_, &'static str>((outer_left, row_stride, clip, pixels))
    };
    let tiles: Result<Vec<_>, _> = match pool {
        Some(pool) => pool.install(|| columns.par_iter().map(render).collect()),
        None => columns.iter().map(render).collect(),
    };
    for (outer_left, row_stride, [left, top, right, bottom], tile) in tiles? {
        let offset = (outer_left + left) as usize * 4;
        let count = (right - left) as usize * 4;
        for (dest, source) in target
            .data_mut()
            .chunks_exact_mut(stride)
            .zip(tile.chunks_exact(row_stride))
            .take(bottom as usize)
            .skip(top as usize)
        {
            let start = left as usize * 4;
            dest[offset..offset + count].copy_from_slice(&source[start..start + count]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    #[test]
    fn chart_strokes_are_identical_at_one_two_and_four_workers() {
        let x: Vec<_> = (0..10_001).map(|index| f64::from(index) / 100.0).collect();
        let mut y: Vec<_> = x.iter().map(|value| value.sin()).collect();
        y[4000..4100].fill(f64::NAN);
        let mut background = Pixmap::new(352, 144).unwrap();
        background.fill(Color::from_rgba8(245, 247, 251, 255));
        for scale in [1.0, 1.75] {
            let view = LineView {
                domain: [1., 99., -1.2, 1.2],
                plot: [8., 8., 172., 58.],
                clip: [7., 7., 174., 60.],
                color: [37, 99, 235, 255],
                width: 1.,
                miter_limit: 2.,
                antialias: 1,
            };
            let mut serial = background.clone();
            draw_chart_line_with_pool(&mut serial, &x, &y, view, true, scale, None).unwrap();
            assert_ne!(serial.data(), background.data());
            for workers in [1, 2, 4] {
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(workers)
                    .build()
                    .unwrap();
                let mut parallel = background.clone();
                draw_chart_line_with_pool(&mut parallel, &x, &y, view, true, scale, Some(&pool))
                    .unwrap();
                assert_eq!(
                    parallel.data(),
                    serial.data(),
                    "{workers} workers, scale {scale}"
                );
            }
        }
    }
}
