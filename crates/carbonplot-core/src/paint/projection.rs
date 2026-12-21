//! Full-resolution line projection for the raster and painter adapters.

use super::polyline_outline::point_eq;

#[derive(Default)]
pub struct ProjectedRun {
    points: Vec<f64>,
}

impl ProjectedRun {
    pub fn append(&mut self, points: Vec<[f64; 2]>) -> bool {
        for point in points {
            if self
                .last()
                .is_some_and(|previous| point_eq(point, previous))
            {
                continue;
            }
            if !point.into_iter().all(|value| value.abs() <= 1e9) {
                return false;
            }
            self.points.extend(point);
        }
        true
    }

    fn last(&self) -> Option<[f64; 2]> {
        let last = self.points.len().checked_sub(2)?;
        Some([self.points[last], self.points[last + 1]])
    }

    pub fn finish(&mut self, close: bool) -> Vec<f64> {
        if close
            && self
                .last()
                .is_some_and(|last| !point_eq([self.points[0], self.points[1]], last))
        {
            self.points.extend_from_within(..2);
        }
        std::mem::take(&mut self.points)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Axis {
    low: f64,
    span: f64,
    length: f64,
    origin: f64,
}

impl Axis {
    fn delta(self, value: f64) -> f64 {
        ((value - self.low) / self.span) * self.length
    }

    fn project(self, index: usize, value: f64) -> f64 {
        if index == 0 {
            self.delta(value) + self.origin
        } else {
            self.origin - self.delta(value)
        }
    }
}

fn axes(domain: [f64; 4], plot: [f64; 4]) -> [Axis; 2] {
    [0, 1].map(|index| {
        let low = domain[2 * index];
        let span = domain[2 * index + 1] - low;
        let length = plot[2 + index];
        Axis {
            low,
            span: crate::numeric::positive_span(span, 1e-12),
            length,
            origin: if index == 0 {
                plot[0]
            } else {
                plot[1] + length
            },
        }
    })
}

fn valid(value: f64) -> bool {
    value.abs() <= 1e100
}

pub fn project_line(
    x: &[f64],
    y: &[f64],
    output: &mut [[f64; 2]],
    domain: [f64; 4],
    plot: [f64; 4],
    allow_coincident: bool,
) -> bool {
    if x.len() != y.len() || x.len() != output.len() || x.is_empty() {
        return false;
    }
    let [x_axis, y_axis] = axes(domain, plot);
    let mut previous = [f64::NAN; 2];
    for ((&x, &y), target) in x.iter().zip(y).zip(output) {
        let point = [x_axis.project(0, x), y_axis.project(1, y)];
        if !point.into_iter().all(valid) || (!allow_coincident && point == previous) {
            return false;
        }
        *target = point;
        previous = point;
    }
    true
}

#[derive(Default)]
pub struct SeriesProjection {
    limits: Option<[[f64; 2]; 2]>,
    keys: [Option<Axis>; 2],
    equal_x: Vec<usize>,
}

impl SeriesProjection {
    /// Update only the axes affected by navigation. The caller retains the output buffer.
    pub fn project(
        &mut self,
        x: &[f64],
        y: &[f64],
        output: &mut [[f64; 2]],
        domain: [f64; 4],
        plot: [f64; 4],
    ) -> bool {
        if x.len() != y.len() || x.len() != output.len() || x.is_empty() {
            return false;
        }
        if self.limits.is_none() {
            self.limits = Some([limits(x), limits(y)]);
        }
        let limits = self.limits.unwrap();
        let axes = axes(domain, plot);
        for (index, axis) in axes.into_iter().enumerate() {
            if self.keys[index] != Some(axis)
                && !limits[index]
                    .into_iter()
                    .all(|value| valid(axis.project(index, value)))
            {
                return false;
            }
        }
        if self.keys[0] != Some(axes[0]) {
            self.equal_x.clear();
            let mut previous = f64::NAN;
            for (index, (&value, point)) in x.iter().zip(output.iter_mut()).enumerate() {
                let x = axes[0].project(0, value);
                if x == previous {
                    self.equal_x.push(index - 1);
                }
                point[0] = x;
                previous = x;
            }
        }
        if self.keys[1] != Some(axes[1]) {
            for (&value, point) in y.iter().zip(output.iter_mut()) {
                point[1] = axes[1].project(1, value);
            }
        }
        self.keys = axes.map(Some);
        !self
            .equal_x
            .iter()
            .any(|&i| output[i][1] == output[i + 1][1])
    }
}

fn limits(values: &[f64]) -> [f64; 2] {
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for &value in values {
        if !value.is_finite() {
            return [f64::NAN; 2];
        }
        low = low.min(value);
        high = high.max(value);
    }
    [low, high]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projected_run_keeps_qt_duplicates_and_closure_across_batches() {
        let mut run = ProjectedRun::default();
        assert!(run.append(vec![[0., 0.], [1., 1.]]));
        assert!(run.append(vec![[1. + 1e-14, 1.], [2., 3.], [1e-13, 0.]]));
        assert_eq!(run.finish(true), [0., 0., 1., 1., 2., 3., 1e-13, 0.]);
        assert!(!run.append(vec![[f64::NAN, 0.]]));
    }

    #[test]
    fn partial_axis_changes_and_invalid_view_keep_the_current_buffer_consistent() {
        let x = [1e16, 1e16 + 2., 1e16 + 4.];
        let y = [1., 1., 3.];
        let mut buffer = [[0.; 2]; 3];
        let mut projection = SeriesProjection::default();
        let domain = [1e16, 1e16 + 4., 0., 4.];
        let mut plot = [22., 14., 200., 120.];
        assert!(projection.project(&x, &y, &mut buffer, domain, plot));
        let first = buffer;
        plot[3] = 160.;
        assert!(projection.project(&x, &y, &mut buffer, domain, plot));
        assert_eq!(first.map(|point| point[0]), buffer.map(|point| point[0]));
        let second = buffer;
        assert!(!projection.project(&x, &y, &mut buffer, domain, [0., 0., 1e110, 1.]));
        assert_eq!(buffer, second);
        plot[2] = 0.;
        assert!(!projection.project(&x, &y, &mut buffer, domain, plot));
        assert!(project_line(&x, &y, &mut buffer, domain, plot, true));
    }
}
