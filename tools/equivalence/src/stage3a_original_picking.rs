// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_picking.rs:1-159
// Source file SHA-256: b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d
//! Retained source-space BVH. Only candidate selection changes; final screen
//! distances and last-source tie breaking match the complete scan exactly.
use super::carbon_plot_paint::{mapped, pick};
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

pub(crate) struct PickIndex {
    points: Vec<Point>,
    nodes: Vec<Node>,
}

impl PickIndex {
    pub(crate) fn new(request: &Value) -> Option<Self> {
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
        result.build(0, result.points.len());
        Some(result)
    }

    fn build(&mut self, start: usize, end: usize) -> usize {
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
            self.points[start..end]
                .select_nth_unstable_by(mid - start, |a, b| a.xy[axis].total_cmp(&b.xy[axis]));
            let left = self.build(start, mid);
            let right = self.build(mid, end);
            self.nodes[node].children = Some((left, right));
        }
        node
    }

    pub(crate) fn pick(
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
