//! Signed cell coverage for a winding-filled stroke outline.
//!
//! The outline follows Qt's logical cubic path. Coverage uses a 26.6 vertex
//! grid and 24.8 edge intersections to match Qt's antialiased raster output.

use super::hairline::RasterImage;

type Point = [f64; 2];
type GridPoint = [i64; 2];
const PIXEL: i64 = 256;

#[derive(Clone, Copy, Default)]
struct Cell {
    height: i64,
    area: i64,
}

struct Coverage {
    cells: Vec<Cell>,
    clip: [i32; 4],
    stride: usize,
}

impl Coverage {
    fn new(clip: [i32; 4]) -> Option<Self> {
        let stride = usize::try_from(clip[2] - clip[0]).ok()? + 1;
        let size = stride.checked_mul(usize::try_from(clip[3] - clip[1]).ok()?)?;
        (size <= 6_000_000).then(|| Self {
            cells: vec![Cell::default(); size],
            clip,
            stride,
        })
    }

    fn edge(&mut self, [x0, y0]: GridPoint, [x1, y1]: GridPoint) {
        if y0 == y1 {
            return;
        }
        let first = (y0.min(y1) >> 8).max(i64::from(self.clip[1]));
        let past = ((y0.max(y1) + PIXEL - 1) >> 8).min(i64::from(self.clip[3]));
        let height = (y1 - y0).abs();
        let dx = x1 - x0;
        for row in first..past {
            let lo = (row * PIXEL).max(y0.min(y1));
            let hi = (row * PIXEL + PIXEL).min(y0.max(y1));
            let (from, to) = if y0 < y1 { (lo, hi) } else { (hi, lo) };
            let start_x = x0 + ((from - y0).abs() * dx).div_euclid(height);
            let end_x = x0 + ((to - y0).abs() * dx).div_euclid(height);
            self.scanline(row, [start_x, from], [end_x, to]);
        }
    }

    fn scanline(&mut self, row: i64, [x0, y0]: GridPoint, [x1, y1]: GridPoint) {
        let [left, top, right, _] = self.clip.map(i64::from);
        let index = (row - top) as usize * self.stride;
        let cells = &mut self.cells[index..index + self.stride];
        let delta = y1 - y0;
        let a = x0 >> 8;
        let b = x1 >> 8;
        if a == b {
            if a < right {
                let cell = &mut cells[(a - left + 1).max(0) as usize];
                cell.height += delta;
                cell.area += ((x0 & 255) + (x1 & 255)) * delta;
            }
            return;
        }
        let low = x0.min(x1);
        let high = x0.max(x1);
        let span = high - low;
        let at = |x: i64| ((x - x0).abs() * delta).div_euclid(span);
        if low < left * PIXEL {
            let boundary = high.min(left * PIXEL);
            cells[0].height += if x0 < x1 {
                at(boundary)
            } else {
                delta - at(boundary)
            };
        }
        let first = (low >> 8).max(left);
        let past = ((high + PIXEL - 1) >> 8).min(right);
        for column in first..past {
            let origin = column * PIXEL;
            let lo = low.max(origin);
            let hi = high.min(origin + PIXEL);
            let height = if x0 < x1 {
                at(hi) - at(lo)
            } else {
                at(lo) - at(hi)
            };
            let cell = &mut cells[(column - left + 1) as usize];
            cell.height += height;
            cell.area += (lo + hi - 2 * origin) * height;
        }
    }

    fn visit(self, odd_even: bool, mut emit: impl FnMut(i32, i32, u8)) {
        let [left, top, _, _] = self.clip;
        for (row, cells) in self.cells.chunks_exact(self.stride).enumerate() {
            let mut height = cells[0].height;
            for (column, cell) in cells[1..].iter().enumerate() {
                height += cell.height;
                let mut amount = ((height * (2 * PIXEL) - cell.area) >> 9).abs();
                if odd_even {
                    amount &= 511;
                    amount = amount.min(512 - amount);
                }
                if amount != 0 {
                    emit(
                        left + column as i32,
                        top + row as i32,
                        amount.min(255) as u8,
                    );
                }
            }
        }
    }

    fn paint(self, image: &mut RasterImage<'_>, color: [u8; 4], backing_x: i32) {
        self.visit(false, |x, y, amount| {
            image.blend([x - backing_x, y], color, u16::from(amount));
        });
    }
}

fn flatten(curve: [Point; 4], threshold: f64, depth: u8, emit: &mut impl FnMut(Point)) {
    let [a, b, c, d] = curve;
    let dx = d[0] - a[0];
    let dy = d[1] - a[1];
    let span = dx.abs() + dy.abs();
    let distance = if span > 1. {
        let cross = |p: Point| (dx * (a[1] - p[1]) - dy * (a[0] - p[0])).abs();
        cross(b) + cross(c)
    } else {
        (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[0] - c[0]).abs() + (a[1] - c[1]).abs()
    };
    if depth == 0 || distance < threshold * span.max(1.) {
        emit(d);
        return;
    }
    let midpoint = |a: Point, b: Point| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
    let ab = midpoint(a, b);
    let bc = midpoint(b, c);
    let cd = midpoint(c, d);
    let abc = midpoint(ab, bc);
    let bcd = midpoint(bc, cd);
    let middle = midpoint(abc, bcd);
    flatten([a, ab, abc, middle], threshold, depth - 1, emit);
    flatten([middle, bcd, cd, d], threshold, depth - 1, emit);
}

/// Rasterize a QDataStream outline on the legacy Qt fallback path.
pub fn raster_outline(
    image: &mut RasterImage<'_>,
    data: &[u8],
    extent: [i32; 2],
    clip: [i32; 4],
    scale: f64,
    offset: f64,
    color: [u8; 4],
) -> Option<()> {
    if data == [0, 0, 0, 0] {
        return Some(());
    }
    let count = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if count == 0
        || count.checked_mul(20)?.checked_add(12)? != data.len()
        || data[data.len() - 4..] != [0, 0, 0, 1]
    {
        return None;
    }
    let elements = data[4..data.len() - 8]
        .as_chunks::<20>()
        .0
        .iter()
        .map(|chunk| {
            let number = |index| f64::from_be_bytes(chunk[index..index + 8].try_into().unwrap());
            (chunk[3], [number(4), number(12)])
        });
    raster_elements(image, elements, extent, clip, scale, offset, color)
}

/// Rasterize the elements of a winding-filled Qt stroke outline.
pub fn raster_elements(
    image: &mut RasterImage<'_>,
    elements: impl Iterator<Item = (u8, Point)>,
    extent: [i32; 2],
    clip: [i32; 4],
    scale: f64,
    offset: f64,
    color: [u8; 4],
) -> Option<()> {
    raster_tile(image, elements, extent, clip, [scale, offset], color, 0)
}

pub fn raster_polyline(
    image: &mut RasterImage<'_>,
    elements: &[(u8, Point)],
    extent: [i32; 2],
    clip: [i32; 4],
    [scale, offset]: [f64; 2],
    color: [u8; 4],
    backing_x: i32,
) -> Option<()> {
    if raster_tile(
        image,
        elements.iter().copied(),
        extent,
        clip,
        [scale, offset],
        color,
        backing_x,
    )
    .is_some()
    {
        return Some(());
    }
    if !(scale.is_finite() && scale > 0. && offset.is_finite())
        || !elements
            .iter()
            .all(|(_, p)| p.iter().all(|v| v.is_finite() && v.abs() <= 1e100))
    {
        return None;
    }
    let device = |[x, y]: Point| [x * scale + offset, y * scale];
    let outside = |p: Point| {
        device(p)
            .into_iter()
            .zip(extent)
            .any(|(v, e)| v < -1024. || v > f64::from(e) + 1024.)
    };
    if !elements.iter().any(|&(_, p)| outside(p))
        || !elements
            .iter()
            .all(|&(_, p)| device(p).into_iter().all(f64::is_finite))
    {
        return None;
    }
    let mut coverage = Coverage::new(clip)?;
    let grid = |p: Point| p.map(|v| (v * 64.).round() as i64 * 4);
    let mut points = Vec::new();
    let mut iter = elements.iter().copied().peekable();
    while let Some((0, start)) = iter.next() {
        points.clear();
        points.push(device(start));
        let mut previous = start;
        while iter.peek().is_some_and(|&(kind, _)| kind != 0) {
            let (kind, p) = iter.next()?;
            if kind == 1 {
                points.push(device(p));
                previous = p;
            } else {
                let (3, control) = iter.next()? else {
                    return None;
                };
                let (3, end) = iter.next()? else {
                    return None;
                };
                let curve = [previous, p, control, end];
                if curve_reaches_device(curve, extent, &device) {
                    flatten(curve, 0.25 / scale, 9, &mut |point| {
                        points.push(device(point))
                    });
                } else {
                    points.push(device(end));
                }
                previous = end;
            }
        }
        clip_contour(&mut points, extent);
        if points.len() > 1 {
            let mut previous = grid(*points.last()?);
            for &point in &points {
                let next = grid(point);
                coverage.edge(previous, next);
                previous = next;
            }
        }
    }
    coverage.paint(image, color, backing_x);
    Some(())
}

fn clip_contour(points: &mut Vec<Point>, extent: [i32; 2]) {
    let mut clipped = Vec::new();
    for (axis, boundary, lower) in [
        (0, 0., true),
        (0, f64::from(extent[0]), false),
        (1, 0., true),
        (1, f64::from(extent[1]), false),
    ] {
        if points.is_empty() {
            return;
        }
        let contains = |point: Point| {
            if lower {
                point[axis] >= boundary
            } else {
                point[axis] <= boundary
            }
        };
        if points.iter().copied().all(contains) {
            continue;
        }
        clipped.clear();
        // Begin at the original move-to. Interpolating from the original
        // start of each edge also preserves the rounding of intersections.
        for (&a, &b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let start_inside = contains(a);
            let end_inside = contains(b);
            if !start_inside && !end_inside {
                continue;
            }
            let intersection = || {
                let t = (boundary - a[axis]) / (b[axis] - a[axis]);
                [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
            };
            let (start, end) = if !start_inside {
                (intersection(), b)
            } else if !end_inside {
                (a, intersection())
            } else {
                (a, b)
            };
            if clipped.last() != Some(&start) {
                clipped.push(start);
            }
            if clipped.last() != Some(&end) {
                clipped.push(end);
            }
        }
        std::mem::swap(points, &mut clipped);
    }
}

fn curve_reaches_device(
    curve: [Point; 4],
    extent: [i32; 2],
    device: &impl Fn(Point) -> Point,
) -> bool {
    let curve = curve.map(device);
    let end_in_view = curve[3]
        .into_iter()
        .zip(extent)
        .all(|(p, bound)| p >= 0. && p <= f64::from(bound));
    end_in_view
        || (0..2).all(|axis| {
            curve.iter().any(|p| p[axis] > 0.)
                && curve.iter().any(|p| p[axis] < f64::from(extent[axis]))
        })
}

fn raster_tile(
    image: &mut RasterImage<'_>,
    elements: impl Iterator<Item = (u8, Point)>,
    extent: [i32; 2],
    clip: [i32; 4],
    [scale, offset]: [f64; 2],
    color: [u8; 4],
    backing_x: i32,
) -> Option<()> {
    if let Some(coverage) = outline_coverage(elements, extent, clip, [scale, offset])? {
        coverage.paint(image, color, backing_x);
    }
    Some(())
}

fn outline_coverage(
    mut elements: impl Iterator<Item = (u8, Point)>,
    extent: [i32; 2],
    clip: [i32; 4],
    [scale, offset]: [f64; 2],
) -> Option<Option<Coverage>> {
    if !(scale.is_finite() && scale > 0. && offset.is_finite()) {
        return None;
    }
    let Some(first) = elements.next() else {
        return Some(None);
    };
    let (0, mut start) = first else {
        return None;
    };
    let mut coverage = Coverage::new(clip)?;
    let device = |[x, y]: Point| [x * scale + offset, y * scale];
    let grid = |p: Point| device(p).map(|p| (p * 64.).round() as i64 * 4);
    let valid = |p| {
        device(p)
            .into_iter()
            .zip(extent)
            .all(|(coordinate, maximum)| {
                coordinate >= -1024. && coordinate <= f64::from(maximum) + 1024.
            })
    };
    if !valid(start) {
        return None;
    }
    let mut previous = start;
    while let Some((kind, point)) = elements.next() {
        match kind {
            0 if valid(point) => {
                coverage.edge(grid(previous), grid(start));
                start = point;
                previous = point;
            }
            1 if valid(point) => {
                coverage.edge(grid(previous), grid(point));
                previous = point;
            }
            2 => {
                let (3, control) = elements.next()? else {
                    return None;
                };
                let (3, end) = elements.next()? else {
                    return None;
                };
                if !valid(end) || ![point, control].into_iter().flatten().all(f64::is_finite) {
                    return None;
                }
                let curve = [previous, point, control, end];
                if curve_reaches_device(curve, extent, &device) {
                    let mut remote = false;
                    flatten(curve, 0.25 / scale, 9, &mut |next| {
                        if !valid(next) {
                            remote = true;
                        }
                        if !remote {
                            coverage.edge(grid(previous), grid(next));
                            previous = next;
                        }
                    });
                    if remote {
                        return None;
                    }
                } else {
                    coverage.edge(grid(previous), grid(end));
                    previous = end;
                }
            }
            _ => return None,
        }
    }
    coverage.edge(grid(previous), grid(start));
    Some(Some(coverage))
}

/// Each clip operation contributes either a union of disjoint device
/// rectangles or one logical painter path. Intersections multiply coverage.
#[derive(Clone)]
pub enum ClipLayer {
    Rectangles(Vec<[i32; 4]>),
    Path {
        elements: Vec<(u8, Point)>,
        odd_even: bool,
    },
}

pub fn clip_mask(
    extent: [i32; 2],
    bounds: [i32; 4],
    scale: f64,
    layers: &[ClipLayer],
) -> Option<Vec<u8>> {
    let [left, top, right, bottom] = bounds;
    if !(0 <= left
        && left < right
        && right <= extent[0]
        && 0 <= top
        && top < bottom
        && bottom <= extent[1])
        || layers.is_empty()
    {
        return None;
    }
    let width = (right - left) as usize;
    let size = width.checked_mul((bottom - top) as usize)?;
    if size > 8_000_000 {
        return None;
    }
    let mut mask = vec![255; size];
    let mut coverage = vec![0; size];
    for layer in layers {
        coverage.fill(0);
        match layer {
            ClipLayer::Rectangles(rectangles) => {
                for &[x0, y0, x1, y1] in rectangles {
                    let x0 = x0.max(left);
                    let x1 = x1.min(right);
                    if x0 < x1 {
                        for y in y0.max(top)..y1.min(bottom) {
                            let row = (y - top) as usize * width;
                            coverage[row + (x0 - left) as usize..row + (x1 - left) as usize]
                                .fill(255);
                        }
                    }
                }
            }
            ClipLayer::Path { elements, odd_even } => {
                if let Some(cells) =
                    outline_coverage(elements.iter().copied(), extent, bounds, [scale, 0.])?
                {
                    cells.visit(*odd_even, |x, y, amount| {
                        coverage[(y - top) as usize * width + (x - left) as usize] = amount;
                    });
                }
            }
        }
        for (mask, &coverage) in mask.iter_mut().zip(&coverage) {
            let product = u16::from(*mask) * u16::from(coverage);
            *mask = ((product + (product >> 8) + 128) >> 8) as u8;
        }
    }
    Some(mask)
}

/// Qt streams the control points followed by the last move and fill rule.
pub fn fill_path(
    image: &mut RasterImage<'_>,
    data: &[u8],
    extent: [i32; 2],
    scale: f64,
    color_at_row: impl Fn(i32) -> [u8; 4],
) -> Option<()> {
    if data == [0, 0, 0, 0] {
        return Some(());
    }
    let count = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize;
    if count == 0 || count.checked_mul(20)?.checked_add(12)? != data.len() {
        return None;
    }
    let odd_even = match &data[data.len() - 4..] {
        [0, 0, 0, 0] => true,
        [0, 0, 0, 1] => false,
        _ => return None,
    };
    let elements = data[4..data.len() - 8]
        .as_chunks::<20>()
        .0
        .iter()
        .map(|chunk| {
            let number = |index| f64::from_be_bytes(chunk[index..index + 8].try_into().unwrap());
            (chunk[3], [number(4), number(12)])
        });
    // The rectangle specialization uses a different sample grid in Qt.
    if count == 5 {
        let points: Vec<_> = elements.clone().collect();
        if points.first()?.1 == points.last()?.1
            && points.windows(2).all(|pair| {
                pair[1].0 == 1 && (pair[0].1[0] == pair[1].1[0] || pair[0].1[1] == pair[1].1[1])
            })
        {
            return None;
        }
    }
    let clip = [0, 0, extent[0], extent[1]];
    if let Some(cells) = outline_coverage(elements, extent, clip, [scale, 0.])? {
        cells.visit(odd_even, |x, y, amount| {
            image.blend([x, y], color_at_row(y), u16::from(amount))
        });
    }
    Some(())
}
