//! Antialiased strokes and rectangular fills on a premultiplied BGRA image.

pub struct RasterImage<'a> {
    pixels: &'a mut [u8],
    stride: usize,
    extent: [f64; 2],
    clip: [i32; 4],
    mask: Option<(&'a [u8], usize)>,
}

impl<'a> RasterImage<'a> {
    pub fn new(pixels: &'a mut [u8], [width, height]: [i32; 2], clip: [i32; 4]) -> Option<Self> {
        let [left, top, right, bottom] = clip;
        if !(1..=32768).contains(&width)
            || !(1..=32768).contains(&height)
            || !(0 <= left && left < right && right <= width)
            || !(0 <= top && top < bottom && bottom <= height)
        {
            return None;
        }
        let stride = width as usize * 4;
        (pixels.len() == stride * height as usize).then_some(Self {
            pixels,
            stride,
            extent: [f64::from(width), f64::from(height)],
            clip,
            mask: None,
        })
    }

    pub fn with_mask(mut self, mask: &'a [u8]) -> Option<Self> {
        let byte_stride = match mask.len() {
            len if len == self.pixels.len() / 4 => 4,
            len if len == self.pixels.len() => 1,
            _ => return None,
        };
        self.mask = Some((mask, byte_stride));
        Some(self)
    }

    pub fn draw_cosmetic(
        &mut self,
        runs: &[&[f64]],
        [scale, offset]: [f64; 2],
        extent: [i32; 2],
        backing_x: i32,
        caps: bool,
        color: [u8; 4],
        opacity: u16,
        dash: Option<(&[f64], f64)>,
    ) -> Option<()> {
        let pattern = match dash {
            Some((values, phase)) if !values.is_empty() && values.len() <= 1024 => {
                Some(CosmeticPattern::new(values, phase)?)
            }
            _ => None,
        };
        self.extent = extent.map(f64::from);
        for run in runs {
            if !run.len().is_multiple_of(2)
                || !run.iter().all(|v| v.is_finite() && v.abs() <= 1e100)
            {
                return None;
            }
            let mut points = run.as_chunks::<2>().0.iter();
            let Some(first) = points.next() else {
                continue;
            };
            let closed = run.len() >= 4 && first == &run[run.len() - 2..];
            let map = |point: &[f64]| [point[0] * scale + offset, point[1] * scale];
            let mut previous = map(first);
            let quantize = |point: [f64; 2]| point.map(|v| (v * 64.) as i64);
            let mut previous_grid = quantize(previous);
            let count = points.len();
            let mut position = pattern.as_ref().map_or(0, |pattern| pattern.offset);
            for (index, point) in points.enumerate() {
                let end = map(point);
                let end_grid = quantize(end);
                // A segment collapsed on the 26.6 grid emits no pixels
                // and does not advance the dash phase.
                if end_grid == previous_grid {
                    previous = end;
                    continue;
                }
                let cap = caps && !closed;
                self.segment(
                    previous,
                    end,
                    [cap && index == 0, cap && index + 1 == count],
                    color,
                    opacity,
                    backing_x,
                    pattern.as_ref(),
                    &mut position,
                );
                previous = end;
                previous_grid = end_grid;
            }
        }
        Some(())
    }

    pub fn draw(
        &mut self,
        points: impl ExactSizeIterator<Item = [f64; 2]>,
        square_caps: bool,
        color: [u8; 3],
    ) {
        let mut points = points;
        let Some(mut previous) = points.next() else {
            return;
        };
        let segments = points.len();
        for (index, point) in points.enumerate() {
            self.segment(
                previous,
                point,
                [
                    square_caps && index == 0,
                    square_caps && index + 1 == segments,
                ],
                [color[2], color[1], color[0], 255],
                256,
                0,
                None,
                &mut 0,
            );
            previous = point;
        }
    }

    fn segment(
        &mut self,
        mut start: [f64; 2],
        mut end: [f64; 2],
        mut caps: [bool; 2],
        color: [u8; 4],
        opacity: u16,
        backing_x: i32,
        pattern: Option<&CosmeticPattern>,
        position: &mut i64,
    ) {
        // Device clipping precedes quantization. The painter's scissor is
        // enforced only at the pixel write, so strip boundaries preserve joins.
        for axis in 0..2 {
            let lower = -1.;
            let upper = self.extent[axis] + 1.;
            if (start[axis] < lower && end[axis] <= lower)
                || (start[axis] > upper && end[axis] >= upper)
            {
                return;
            }
            let side = 1 - axis;
            let bounded = start[axis].clamp(lower, upper);
            if bounded != start[axis] {
                start[side] +=
                    (end[side] - start[side]) / (end[axis] - start[axis]) * (bounded - start[axis]);
                start[axis] = bounded;
            }
            let bounded = end[axis].clamp(lower, upper);
            if bounded != end[axis] {
                end[side] +=
                    (end[side] - start[side]) / (end[axis] - start[axis]) * (bounded - end[axis]);
                end[axis] = bounded;
            }
        }
        let mut a = start.map(|value| (value * 64.) as i64);
        let mut b = end.map(|value| (value * 64.) as i64);
        let major = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
        let minor = 1 - major;
        if a[major] == b[major] {
            return;
        }
        let reverse = a[major] > b[major];
        if reverse {
            std::mem::swap(&mut a, &mut b);
            caps.swap(0, 1);
        }
        let slope = ((b[minor] - a[minor]) << 16) / (b[major] - a[major]);
        let mut sample = (a[minor] - 32) * 1024 - ((((a[major] & 63) - 32) * slope) >> 6);
        if caps[0] {
            a[major] -= 32;
            sample -= slope >> 1;
        }
        if caps[1] {
            b[major] += 32;
        }
        let origin = if major == 0 { i64::from(backing_x) } else { 0 };
        let begin = (a[major] >> 6).max(i64::from(self.clip[major]) + origin);
        let end = ((b[major] + 63) >> 6).min(i64::from(self.clip[major + 2]) + origin);
        let mut dash =
            pattern.map(|pattern| pattern.segment(reverse, a[major], b[major], position));
        let skip = begin - (a[major] >> 6);
        if let Some(dash) = &mut dash {
            for _ in 0..skip {
                dash.advance();
            }
        }
        sample += skip * slope;
        for pos in begin..end {
            if let Some(dash) = &mut dash {
                let paint = dash.on();
                dash.advance();
                if !paint {
                    sample += slope;
                    continue;
                }
            }
            let edge = pos * 64;
            let length = (edge + 64).min(b[major]) - edge.max(a[major]);
            let cross = (sample >> 16) as i32;
            let fraction = (sample >> 8) & 255;
            let coverage = [((255 - fraction) * length) >> 6, (fraction * length) >> 6];
            for (neighbor, alpha) in coverage.into_iter().enumerate() {
                let mut pixel = [0; 2];
                pixel[major] = pos as i32;
                pixel[minor] = cross + neighbor as i32;
                pixel[0] -= backing_x;
                let alpha = (opacity * alpha as u16) >> 8;
                if alpha != 0
                    && pixel[minor] >= self.clip[minor]
                    && pixel[minor] < self.clip[minor + 2]
                {
                    self.blend(pixel, color, alpha);
                }
            }
            sample += slope;
        }
    }

    pub fn fill_rectangle(&mut self, rect: [i32; 4], clockwise: bool, color: [u8; 4]) {
        let adjustment = if clockwise { 15 } else { 0 };
        self.fill_area::<64>(
            rect.map(i64::from),
            |_| color,
            |area| ((area + adjustment) >> 4).min(255),
        );
    }

    pub fn draw_heatmap_cell(
        &mut self,
        [left, top, width, height]: [f64; 4],
        color: [u8; 4],
        border: [u8; 3],
    ) {
        let right = left + width;
        let bottom = top + height;
        // Qt's rectangular fill samples the flat-ended horizontal stroke in
        // 16.16 coordinates. Its center and extents include the stroke ratio.
        let ratio = height / width;
        let center_y = (top + bottom) * 0.5;
        let half_height = ratio * ((right - left) * 0.5);
        let y0 = center_y - half_height;
        let y1 = center_y + half_height;
        let center_x = (left + right) * 0.5;
        let half_width = (0.5 * (1. / ratio)) * (y1 - y0);
        let x0 = center_x - half_width;
        let x1 = center_x + half_width;
        if ((x1 - x0) * 64.) as i32 != 0 && ((y1 - y0) * 64.) as i32 != 0 {
            let bounds = [x0, y0, x1, y1].map(|v| (v * 65536.) as i64);
            self.fill_area::<65536>(bounds, |_| color, |area| (area * 255) >> 32);
        }
        self.draw(
            [
                [left, top],
                [right, top],
                [right, bottom],
                [left, bottom],
                [left, top],
            ]
            .into_iter(),
            false,
            border,
        );
    }

    pub fn fill_gradient_rect(&mut self, rect: [f64; 4], rows: &[[u8; 4]]) -> Option<()> {
        let [left, y, width, height] = rect;
        if !rect.iter().all(|v| v.is_finite() && v.abs() <= 1e8) || width < 0. || height < 0. {
            return None;
        }
        if width == 0. || height == 0. {
            return Some(());
        }
        let right = left + width;
        let bottom = y + height;
        let ratio = (bottom - y) / (right - left);
        let center = (y + bottom) * 0.5;
        let half = ratio * ((right - left) * 0.5);
        let top = center - half;
        let bottom = center + half;
        if ((right - left) * 64.) as i32 != 0 && ((bottom - top) * 64.) as i32 != 0 {
            let bounds = [left, top, right, bottom].map(|v| (v * 65536.) as i64);
            self.fill_area::<65536>(bounds, |y| rows[y as usize], |area| (area * 255) >> 32);
        }
        Some(())
    }

    fn fill_area<const UNIT: i64>(
        &mut self,
        [left, top, right, bottom]: [i64; 4],
        color: impl Fn(i32) -> [u8; 4],
        alpha: impl Fn(i64) -> i64,
    ) {
        let first_y = top.div_euclid(UNIT).max(i64::from(self.clip[1]));
        let past_y = (bottom + UNIT - 1)
            .div_euclid(UNIT)
            .min(i64::from(self.clip[3]));
        let first_x = left.div_euclid(UNIT).max(i64::from(self.clip[0]));
        let past_x = (right + UNIT - 1)
            .div_euclid(UNIT)
            .min(i64::from(self.clip[2]));
        for y in first_y..past_y {
            let length_y = (y * UNIT + UNIT).min(bottom) - (y * UNIT).max(top);
            for x in first_x..past_x {
                let length_x = (x * UNIT + UNIT).min(right) - (x * UNIT).max(left);
                let coverage = alpha(length_x * length_y);
                if coverage > 0 {
                    self.blend([x as i32, y as i32], color(y as i32), coverage as u16);
                }
            }
        }
    }

    #[inline]
    pub(super) fn blend(&mut self, [x, y]: [i32; 2], color: [u8; 4], coverage: u16) {
        let index = y as usize * self.stride + x as usize * 4;
        let coverage = if let Some((mask, byte_stride)) = self.mask {
            u16::from(multiply_byte(
                u16::from(mask[index / byte_stride]),
                coverage,
            ))
        } else {
            coverage
        };
        let inverse = 255 - u16::from(multiply_byte(u16::from(color[3]), coverage));
        for (dest, color) in self.pixels[index..index + 4].iter_mut().zip(color) {
            let foreground = multiply_byte(u16::from(color), coverage);
            let background = multiply_byte(u16::from(*dest), inverse);
            *dest = foreground + background;
        }
    }
}

#[inline]
fn multiply_byte(byte: u16, alpha: u16) -> u8 {
    let value = byte * alpha;
    ((value + (value >> 8) + 128) >> 8) as u8
}

struct CosmeticPattern {
    forward: Vec<i64>,
    backward: Vec<i64>,
    period: i64,
    offset: i64,
}

impl CosmeticPattern {
    fn new(pattern: &[f64], offset: f64) -> Option<Self> {
        if !offset.is_finite() || !pattern.iter().all(|v| v.is_finite()) {
            return None;
        }
        let lengths: Vec<i64> = pattern
            .iter()
            .map(|v| ((v * 64.) as i64).clamp(1, 65536))
            .collect();
        let ends = |iterator: &mut dyn Iterator<Item = &i64>| {
            let mut end = 0;
            iterator
                .map(|length| {
                    end += length;
                    end
                })
                .collect()
        };
        let period = lengths.iter().sum();
        Some(Self {
            forward: ends(&mut lengths.iter()),
            backward: ends(&mut lengths.iter().rev()),
            period,
            offset: ((offset * 64.) as i64).rem_euclid(period),
        })
    }

    fn segment(
        &self,
        reverse: bool,
        start: i64,
        stop: i64,
        position: &mut i64,
    ) -> CosmeticDash<'_> {
        let distance = stop - start;
        let phase = if reverse {
            self.period - *position - distance
        } else {
            *position
        };
        let offset = (phase - ((start & 63) - 32)).rem_euclid(self.period);
        let ends = if reverse {
            &self.backward
        } else {
            &self.forward
        };
        *position = (*position + distance) % self.period;
        CosmeticDash {
            ends,
            offset,
            period: self.period,
            reverse,
            index: ends.partition_point(|&end| end <= offset),
        }
    }
}

struct CosmeticDash<'a> {
    ends: &'a [i64],
    offset: i64,
    period: i64,
    reverse: bool,
    index: usize,
}

impl CosmeticDash<'_> {
    fn on(&self) -> bool {
        self.index.is_multiple_of(2) != self.reverse
    }

    fn advance(&mut self) {
        self.offset += 64;
        if self.offset >= self.ends[self.index] {
            self.index = (self.index + 1) % self.ends.len();
        }
        self.offset %= self.period;
    }
}
