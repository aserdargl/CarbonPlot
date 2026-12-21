//! Single-device-pixel antialiasing for opaque strokes.
//! Every segment contributes its own dominant-axis coverage to two neighboring pixels.

use super::LineView;

const SUBPIXEL_BITS: u32 = 6;
const INTERPOLATION_BITS: u32 = 16;
const SUBPIXEL: i32 = 1 << SUBPIXEL_BITS;
const MIDPOINT: i32 = SUBPIXEL / 2;
const MAX_COORDINATE: f64 = 2_000_000.0;

pub(super) fn rasterize(x: &[f64], y: &[f64], view: LineView) -> Result<Vec<u8>, &'static str> {
    let [left, top, width, height] = view.clip.map(|value| value as i32);
    let mut mask = Coverage {
        pixels: vec![0; width as usize * height as usize],
        width,
        height,
    };
    let [min_x, max_x, min_y, max_y] = view.domain;
    let [plot_x, plot_y, plot_width, plot_height] = view.plot;
    let x_scale = plot_width / carbonplot_core::numeric::positive_span(max_x - min_x, 1e-12);
    let y_scale = plot_height / carbonplot_core::numeric::positive_span(max_y - min_y, 1e-12);
    let mut previous = None;
    let mut segment_start = None;
    let mut first_segment = true;
    for (&raw_x, &raw_y) in x.iter().zip(y) {
        if !raw_x.is_finite() || !raw_y.is_finite() {
            if let (Some(start), Some(end)) = (segment_start.take(), previous) {
                mask.segment(start, end, first_segment, true);
            }
            previous = None;
            first_segment = true;
            continue;
        }
        let px = plot_x + (raw_x - min_x) * x_scale;
        let py = (plot_y + plot_height) - (raw_y - min_y) * y_scale;
        if !(px.abs() <= MAX_COORDINATE && py.abs() <= MAX_COORDINATE) {
            return Err("Sample projects outside representable raster coordinates");
        }
        let point = [
            (px * f64::from(SUBPIXEL)) as i32 - left * SUBPIXEL,
            (py * f64::from(SUBPIXEL)) as i32 - top * SUBPIXEL,
        ];
        if let Some(end) = previous {
            if end == point {
                // A segment with coincident raster endpoints has zero coverage.
                // Delay the cap so repeated endpoints retain the end of the run.
                continue;
            }
            if let Some(start) = segment_start.replace(end) {
                mask.segment(start, end, first_segment, false);
                first_segment = false;
            }
        }
        previous = Some(point);
    }
    if let (Some(start), Some(end)) = (segment_start, previous) {
        mask.segment(start, end, first_segment, true);
    }
    Ok(mask.pixels)
}

struct Coverage {
    pixels: Vec<u8>,
    width: i32,
    height: i32,
}

impl Coverage {
    fn segment(&mut self, start: [i32; 2], end: [i32; 2], start_cap: bool, end_cap: bool) {
        let vertical = (end[1] - start[1]).abs() > (end[0] - start[0]).abs();
        let major = usize::from(vertical);
        let minor = 1 - major;
        if start[major] == end[major] {
            return;
        }
        let (start, end, start_cap, end_cap) = if start[major] < end[major] {
            (start, end, start_cap, end_cap)
        } else {
            (end, start, end_cap, start_cap)
        };
        let span_start = start[major] - if start_cap { MIDPOINT } else { 0 };
        let span_end = end[major] + if end_cap { MIDPOINT } else { 0 };
        let first = (span_start >> SUBPIXEL_BITS).max(0);
        let major_size = if vertical { self.height } else { self.width };
        let past = ((span_end + SUBPIXEL - 1) >> SUBPIXEL_BITS).min(major_size);
        if first >= past {
            return;
        }
        let slope = (i64::from(end[minor] - start[minor]) << INTERPOLATION_BITS)
            / i64::from(end[major] - start[major]);
        let first_center = first * SUBPIXEL + MIDPOINT - start[major];
        let mut sample = (i64::from(start[minor] - MIDPOINT)
            << (INTERPOLATION_BITS - SUBPIXEL_BITS))
            + ((i64::from(first_center) * slope) >> SUBPIXEL_BITS);
        for pixel in first..past {
            let pixel_start = pixel * SUBPIXEL;
            let coverage = span_end.min(pixel_start + SUBPIXEL) - span_start.max(pixel_start);
            let neighbor = (sample >> INTERPOLATION_BITS) as i32;
            let fraction = ((sample >> (INTERPOLATION_BITS - 8)) & 255) as i32;
            self.blend(
                pixel,
                neighbor,
                vertical,
                (((255 - fraction) * coverage) >> SUBPIXEL_BITS) as u8,
            );
            self.blend(
                pixel,
                neighbor + 1,
                vertical,
                ((fraction * coverage) >> SUBPIXEL_BITS) as u8,
            );
            sample += slope;
        }
    }

    #[inline]
    fn blend(&mut self, major: i32, minor: i32, vertical: bool, alpha: u8) {
        let (x, y) = if vertical {
            (minor, major)
        } else {
            (major, minor)
        };
        if alpha == 0 || x < 0 || x >= self.width || y < 0 || y >= self.height {
            return;
        }
        let dest = &mut self.pixels[y as usize * self.width as usize + x as usize];
        let inverse = u16::from(255 - alpha);
        *dest = alpha + ((u16::from(*dest) * inverse + 127) / 255) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coincident_raster_endpoints_keep_square_caps_at_gaps_and_at_the_end() {
        let view = LineView {
            domain: [0., 16., 0., 8.],
            plot: [0., 0., 16., 8.],
            clip: [0., 0., 16., 8.],
            color: [0, 0, 0, 255],
            width: 1.,
            miter_limit: 2.,
            antialias: 1,
        };
        let gap = f64::NAN;
        let reference =
            rasterize(&[2., 5., 6., 8., 12.], &[3.5, 3.5, gap, 3.5, 3.5], view).unwrap();
        let repeated = rasterize(
            &[2., 2.001, 5., 5.001, 6., 8., 8.001, 12., 12.001],
            &[3.5, 3.5, 3.5, 3.5, gap, 3.5, 3.5, 3.5, 3.5],
            view,
        )
        .unwrap();
        assert_eq!(repeated, reference);
        assert!(reference[4 * 16 + 5] > 0);
        assert_eq!(reference[4 * 16 + 6], 0);
    }

    #[test]
    fn a_single_source_spike_inside_one_subpixel_column_remains_visible() {
        let view = LineView {
            domain: [0., 16., 0., 8.],
            plot: [0., 0., 16., 8.],
            clip: [0., 0., 16., 8.],
            color: [0, 0, 0, 255],
            width: 1.,
            miter_limit: 2.,
            antialias: 1,
        };
        let x: Vec<_> = (0..=4096).map(|index| f64::from(index) / 256.0).collect();
        let mut y = vec![4.0; x.len()];
        let flat = rasterize(&x, &y, view).unwrap();
        y[2049] = 7.5;
        let peak = rasterize(&x, &y, view).unwrap();
        assert_eq!(flat[8], 0);
        assert!(peak[8] > 0);
    }
}
