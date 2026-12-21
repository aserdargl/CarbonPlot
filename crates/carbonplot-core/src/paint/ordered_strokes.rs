use super::{
    hairline::RasterImage,
    mapped,
    polyline_outline::{polyline_outline, Cap, Join, Stroke},
    wide_stroke::raster_polyline,
};
use rayon::prelude::*;
use std::sync::OnceLock;

const TILE: i32 = 64;
const GUTTER: i32 = 4;
static POOL: OnceLock<Option<rayon::ThreadPool>> = OnceLock::new();

/// Full-resolution, gapless samples in ascending X order.
#[derive(Clone, Copy)]
pub enum Samples<'a> {
    Columns(&'a [f64], &'a [f64]),
    Retained(&'a [Option<[f64; 2]>]),
}

impl Samples<'_> {
    fn len(self) -> usize {
        match self {
            Self::Columns(x, _) => x.len(),
            Self::Retained(points) => points.len(),
        }
    }

    fn point(self, i: usize) -> Option<[f64; 2]> {
        match self {
            Self::Columns(x, y) => Some([*x.get(i)?, *y.get(i)?]),
            Self::Retained(points) => points[i],
        }
    }

    fn lower_bound(self, mut predicate: impl FnMut(f64) -> bool) -> usize {
        let (mut left, mut right) = (0, self.len());
        while left < right {
            let center = left + (right - left) / 2;
            if self.point(center).is_some_and(|[x, _]| predicate(x)) {
                left = center + 1;
            } else {
                right = center;
            }
        }
        left
    }
}

#[derive(Clone, Copy)]
pub struct OrderedStroke<'a> {
    pub samples: Samples<'a>,
    /// Premultiplied color in the destination byte order.
    pub color: [u8; 4],
    pub width: f64,
    pub margin: f64,
}

#[derive(Clone, Copy)]
pub struct View {
    pub extent: [i32; 2],
    pub clip: [i32; 4],
    pub domain: [f64; 4],
    pub plot: [f64; 4],
    pub scale: f64,
}

/// Blend ordered series onto disjoint physical tiles, in series order.
/// Publish no bytes if any tile is ineligible.
pub fn paint(pixels: &mut [u8], view: View, strokes: &[OrderedStroke<'_>]) -> Option<()> {
    let [width, height] = view.extent;
    let [left, top, right, bottom] = view.clip;
    if !(1..=32768).contains(&width)
        || !(1..=32768).contains(&height)
        || !(0 <= left
            && left < right
            && right <= width
            && 0 <= top
            && top < bottom
            && bottom <= height)
        || !(view.scale.is_finite() && view.scale > 0.0)
        || pixels.len() != width as usize * height as usize * 4
        || !view.domain.iter().chain(&view.plot).all(|v| v.is_finite())
        || !(view.domain[0] < view.domain[1]
            && view.domain[2] < view.domain[3]
            && view.plot[2] > 0.0
            && view.plot[3] > 0.0)
        || strokes
            .iter()
            .any(|stroke| !valid_stroke(stroke, view.scale))
    {
        return None;
    }
    let columns: Vec<_> = (left / TILE * TILE..right).step_by(TILE as usize).collect();
    let pool = POOL.get_or_init(|| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(
                std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(12),
            )
            .build()
            .ok()
    });
    let immutable = &*pixels;
    let render = |&start| paint_tile(immutable, view, strokes, start);
    let tiles: Vec<_> = if let Some(pool) = pool {
        pool.install(|| columns.par_iter().map(render).collect::<Option<_>>())?
    } else {
        columns.iter().map(render).collect::<Option<_>>()?
    };
    let stride = width as usize * 4;
    for tile in tiles {
        let offset = (tile.origin + tile.left) as usize * 4;
        let begin = tile.left as usize * 4;
        let len = (tile.right - tile.left) as usize * 4;
        for (target, source) in pixels
            .chunks_exact_mut(stride)
            .zip(tile.bytes.chunks_exact(tile.stride))
            .take(bottom as usize)
            .skip(top as usize)
        {
            target[offset..offset + len].copy_from_slice(&source[begin..begin + len]);
        }
    }
    Some(())
}

fn valid_stroke(stroke: &OrderedStroke<'_>, scale: f64) -> bool {
    let width = stroke.width * scale;
    (width > 1.0 || (stroke.width == 1.0 && scale == 1.0 && stroke.color[3] == 255))
        && width.is_finite()
        && stroke.margin.is_finite()
        && stroke.margin >= 0.
        && match stroke.samples {
            Samples::Columns(x, y) => x.len() == y.len(),
            Samples::Retained(_) => true,
        }
}

struct Tile {
    bytes: Vec<u8>,
    stride: usize,
    origin: i32,
    left: i32,
    right: i32,
}

fn paint_tile(
    background: &[u8],
    view: View,
    strokes: &[OrderedStroke<'_>],
    start: i32,
) -> Option<Tile> {
    let [width, height] = view.extent;
    let [left, top, right, bottom] = view.clip;
    let end = (start + TILE).min(width);
    let origin = (start - GUTTER).max(0);
    let far = (end + GUTTER).min(width);
    let local = [far - origin, height];
    let clip = [
        left.max(start) - origin,
        top,
        right.min(end) - origin,
        bottom,
    ];
    let stride = local[0] as usize * 4;
    let mut bytes = Vec::with_capacity(stride * height as usize);
    for row in background.chunks_exact(width as usize * 4) {
        bytes.extend_from_slice(&row[origin as usize * 4..far as usize * 4]);
    }
    let mut image = RasterImage::new(&mut bytes, local, clip)?;
    let screen_x = |x| mapped(x, view.domain[2], view.domain, view.plot)[0];
    let mut projected = Vec::new();
    for stroke in strokes {
        let low = f64::from(start) / view.scale - stroke.margin;
        let high = f64::from(start + TILE) / view.scale + stroke.margin;
        let first = stroke
            .samples
            .lower_bound(|x| screen_x(x) < low)
            .saturating_sub(1);
        let past =
            (stroke.samples.lower_bound(|x| screen_x(x) <= high) + 1).min(stroke.samples.len());
        projected.clear();
        for i in first..past {
            let [x, y] = stroke.samples.point(i)?;
            let point = mapped(x, y, view.domain, view.plot);
            if !point.iter().all(|p| p.abs() <= 1e100) {
                return None;
            }
            if !projected.ends_with(&point) {
                projected.extend(point);
            }
        }
        if projected.len() < 4 {
            continue;
        }
        if stroke.width == 1. && view.scale == 1. {
            let offset = f64::from(origin);
            let [a, b, c, _] = stroke.color;
            image.draw(
                projected
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|p| [p[0] - offset, p[1]]),
                true,
                [c, b, a],
            );
        } else {
            let outline = polyline_outline(
                [projected.as_slice()],
                Stroke {
                    cap: Cap::Square,
                    join: Join::Bevel,
                    width: stroke.width,
                    miter_limit: 2.,
                },
                true,
            )?;
            raster_polyline(
                &mut image,
                &outline,
                local,
                clip,
                [view.scale, -f64::from(origin)],
                stroke.color,
                0,
            )?;
        }
    }
    Some(Tile {
        bytes,
        stride,
        origin,
        left: clip[0],
        right: clip[2],
    })
}
