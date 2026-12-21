// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_picking.rs:1-159
// Source file SHA-256: b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d
//! Retained source-space BVH. Only candidate selection changes; final screen
//! distances and last-source tie breaking match the complete scan exactly.
use crate::paint::{mapped, pick};
use serde_json::Value;

type Hit = (usize, usize, f64, f64, f64, f64);

#[derive(Clone, Copy)]
struct Point {
    source: (usize, usize),
    xy: [f64; 2],
}

struct Node {
    bounds: [f64; 4],
    range: std::ops::Range<usize>,
    children: Option<(usize, usize)>,
}

/// Picking for host-rendered frames. Coordinates are already in screen space,
/// so no data-to-screen remapping participates in the distance calculation.
pub struct ScreenHitIndex {
    finite: PickIndex,
    other: Vec<Point>,
    rectangles: Vec<(usize, [f64; 4])>,
}

impl ScreenHitIndex {
    pub fn new(points: Vec<(usize, [f64; 2])>, rectangles: Vec<(usize, [f64; 4])>) -> Self {
        let (points, other) = points
            .into_iter()
            .map(|(index, xy)| Point {
                source: (0, index),
                xy,
            })
            .partition(|point| point.xy.iter().all(|value| value.is_finite()));
        let mut finite = PickIndex {
            points,
            nodes: Vec::new(),
        };
        if finite.points.len() >= 256 {
            let ordered = finite
                .points
                .windows(2)
                .all(|pair| pair[0].xy[0] <= pair[1].xy[0]);
            finite.build(0, finite.points.len(), ordered.then_some(0));
        }
        Self {
            finite,
            other,
            rectangles,
        }
    }

    pub fn pick(&self, position: [f64; 2], radius: f64) -> Option<usize> {
        let radius_squared = radius * radius;
        let mut best = None;
        let mut distance = radius_squared;
        let consider = |point: &Point, best: &mut Option<usize>, distance: &mut f64| {
            let dx = position[0] - point.xy[0];
            let dy = position[1] - point.xy[1];
            let next = dx * dx + dy * dy;
            if next < *distance
                || (next == *distance && best.is_none_or(|index| point.source.1 > index))
            {
                *best = Some(point.source.1);
                *distance = next;
            }
        };
        if self.finite.nodes.is_empty()
            || !radius_squared.is_finite()
            || !position.iter().all(|value| value.is_finite())
        {
            for point in self.finite.points.iter().chain(&self.other) {
                consider(point, &mut best, &mut distance);
            }
        } else {
            let mut stack = vec![0];
            while let Some(index) = stack.pop() {
                let node = &self.finite.nodes[index];
                let [x0, x1, y0, y1] = node.bounds;
                let dx = (x0 - position[0]).max(position[0] - x1).max(0.);
                let dy = (y0 - position[1]).max(position[1] - y1).max(0.);
                if dx * dx + dy * dy > distance {
                    continue;
                }
                if let Some((left, right)) = node.children {
                    stack.push(left);
                    stack.push(right);
                } else {
                    for point in &self.finite.points[node.range.clone()] {
                        consider(point, &mut best, &mut distance);
                    }
                }
            }
        }
        best.or_else(|| {
            self.rectangles
                .iter()
                .rev()
                .find(|(_, rect)| contains_screen_point(*rect, position))
                .map(|(index, _)| *index)
        })
    }
}

pub(crate) fn contains_screen_point([x, y, width, height]: [f64; 4], [px, py]: [f64; 2]) -> bool {
    let [left, right] = if width < 0. {
        [x + width, x]
    } else {
        [x, x + width]
    };
    let [top, bottom] = if height < 0. {
        [y + height, y]
    } else {
        [y, y + height]
    };
    // QRectF compares the effective edges, including inclusive ties and
    // unordered inputs, and rejects collapsed edges after rounding.
    !(left == right || top == bottom || px < left || px > right || py < top || py > bottom)
}

pub struct PickIndex {
    points: Vec<Point>,
    nodes: Vec<Node>,
}

impl PickIndex {
    pub(crate) fn from_ordered_line(samples: &[[f64; 2]]) -> Self {
        let points = samples
            .iter()
            .copied()
            .enumerate()
            .map(|(i, xy)| Point { source: (0, i), xy })
            .collect();
        let mut index = Self {
            points,
            nodes: Vec::new(),
        };
        index.build_ordered(0, samples.len());
        index
    }

    fn build_ordered(&mut self, start: usize, end: usize) -> usize {
        let node = self.nodes.len();
        self.nodes.push(Node {
            bounds: [0.; 4],
            range: start..end,
            children: None,
        });
        let xs = [self.points[start].xy[0], self.points[end - 1].xy[0]];
        let (low, high, children) = if end - start <= 32 {
            let (low, high) = self.points[start..end]
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                    (low.min(p.xy[1]), high.max(p.xy[1]))
                });
            (low, high, None)
        } else {
            let mid = (start + end) / 2;
            let left = self.build_ordered(start, mid);
            let right = self.build_ordered(mid, end);
            let a = self.nodes[left].bounds;
            let b = self.nodes[right].bounds;
            (a[2].min(b[2]), a[3].max(b[3]), Some((left, right)))
        };
        self.nodes[node].bounds = [xs[0], xs[1], low, high];
        self.nodes[node].children = children;
        node
    }

    pub fn new(request: &Value) -> Option<Self> {
        let entries = request["entries"].as_array()?;
        let count: usize = entries
            .iter()
            .map(|e| e["x"].as_array().map_or(0, Vec::len))
            .sum();
        // Small sources are faster without building an index.
        if count < 256 {
            return None;
        }
        let mut points = Vec::with_capacity(count);
        for (series, entry) in entries.iter().enumerate() {
            for (index, (x, y)) in entry["x"]
                .as_array()?
                .iter()
                .zip(entry["y"].as_array()?)
                .enumerate()
            {
                if let Some((x, y)) = x.as_f64().zip(y.as_f64()) {
                    if !x.is_finite() || !y.is_finite() {
                        return None;
                    }
                    points.push(Point {
                        source: (series, index),
                        xy: [x, y],
                    });
                }
            }
        }
        if points.len() < 256 {
            return None;
        }
        let mut result = Self {
            points,
            nodes: Vec::new(),
        };
        let sorted_x = result
            .points
            .windows(2)
            .all(|p| !p[0].xy[0].total_cmp(&p[1].xy[0]).is_gt());
        result.build(0, result.points.len(), sorted_x.then_some(0));
        Some(result)
    }

    fn build(&mut self, start: usize, end: usize, sorted_axis: Option<usize>) -> usize {
        let mut bounds = [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in &self.points[start..end] {
            bounds[0] = bounds[0].min(p.xy[0]);
            bounds[1] = bounds[1].max(p.xy[0]);
            bounds[2] = bounds[2].min(p.xy[1]);
            bounds[3] = bounds[3].max(p.xy[1]);
        }
        let node = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            range: start..end,
            children: None,
        });
        if end - start > 32 {
            let axis = usize::from(bounds[3] - bounds[2] > bounds[1] - bounds[0]);
            let mid = (start + end) / 2;
            let child_order = sorted_axis.filter(|&sorted| sorted == axis);
            if child_order.is_none() {
                self.points[start..end]
                    .select_nth_unstable_by(mid - start, |a, b| a.xy[axis].total_cmp(&b.xy[axis]));
            }
            let left = self.build(start, mid, child_order);
            let right = self.build(mid, end, child_order);
            self.nodes[node].children = Some((left, right));
        }
        node
    }

    pub fn pick(
        &self,
        request: &Value,
        d: [f64; 4],
        r: [f64; 4],
        position: [f64; 2],
        radius: f64,
    ) -> Option<Hit> {
        if !d
            .iter()
            .chain(r.iter())
            .chain(position.iter())
            .all(|x| x.is_finite())
            || !(radius * radius).is_finite()
        {
            if request["entries"][0]["x"].is_null() {
                // An ordered line stores its complete source points here.
                return self.points.iter().fold(None, |best: Option<Hit>, p| {
                    let [x, y] = p.xy;
                    let [px, py] = mapped(x, y, d, r);
                    let distance = best.map_or(radius * radius, |hit| {
                        (position[0] - hit.4).powi(2) + (position[1] - hit.5).powi(2)
                    });
                    let next = (position[0] - px).powi(2) + (position[1] - py).powi(2);
                    if next <= distance {
                        Some((0, p.source.1, x, y, px, py))
                    } else {
                        best
                    }
                });
            }
            return pick(request, d, r, position, radius);
        }
        let mut distance = radius * radius;
        let mut result: Option<Hit> = None;
        let mut stack = vec![0];
        while let Some(index) = stack.pop() {
            let node = &self.nodes[index];
            let lo = mapped(node.bounds[0], node.bounds[2], d, r);
            let hi = mapped(node.bounds[1], node.bounds[3], d, r);
            // Project bounds using the SAME arithmetic as each point. Avoid an
            // inverse transform, which can lose small spans at large origins.
            // Nonfinite projections cannot safely exclude a node.
            if lo.iter().chain(hi.iter()).all(|v| v.is_finite()) {
                let outside = (0..2).any(|axis| {
                    let low = lo[axis].min(hi[axis]);
                    let high = lo[axis].max(hi[axis]);
                    let guard = 1e-9
                        + 64.
                            * f64::EPSILON
                            * (low.abs().max(high.abs()).max(position[axis].abs()));
                    high < position[axis] - radius.abs() - guard
                        || low > position[axis] + radius.abs() + guard
                });
                if outside {
                    continue;
                }
            }
            if let Some((left, right)) = node.children {
                stack.push(right);
                stack.push(left);
            } else {
                for point in &self.points[node.range.clone()] {
                    let [x, y] = point.xy;
                    let [px, py] = mapped(x, y, d, r);
                    let next = (position[0] - px).powi(2) + (position[1] - py).powi(2);
                    if next <= distance
                        && (next < distance
                            || result.is_none_or(|hit| point.source > (hit.0, hit.1)))
                    {
                        distance = next;
                        result = Some((point.source.0, point.source.1, x, y, px, py));
                    }
                }
            }
        }
        result
    }
}

#[cfg(test)]
mod screen_tests {
    use super::*;

    #[test]
    fn screen_index_uses_inclusive_point_radius_then_last_rectangle() {
        let mut points: Vec<_> = (0..800).map(|i| (i, [100. + i as f64, 300.])).collect();
        points.extend([
            (800, [8., 10.]),
            (801, [12., 10.]),
            (802, [f64::INFINITY, 0.]),
        ]);
        let index = ScreenHitIndex::new(
            points,
            vec![
                (0, [0., 0., 25., 25.]),
                (1, [30., 30., -20., -20.]),
                (2, [10., 10., 0., 5.]),
            ],
        );
        assert_eq!(index.pick([10., 10.], 2.), Some(801));
        assert_eq!(index.pick([10., 10.], 1.), Some(1));
        assert_eq!(index.pick([0., 0.], 0.), Some(0));
        assert_eq!(index.pick([0., 0.], f64::INFINITY), Some(800));
        assert_eq!(index.pick([99., 99.], 0.), None);
    }
}
