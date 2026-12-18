use super::{LayoutCore, Result};

use crate::paint::strip_plan::BLOCK_SIZE;

pub struct LineSource {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub breaks: Vec<isize>,
    pub ordered: bool,
    pub backwards_run: bool,
    pub block_bounds: Option<(Vec<f64>, Vec<f64>)>,
    pub y_bounds: Option<(f64, f64)>,
}

impl LayoutCore {
    /// Prepare the same identity-projected vertices used by the legacy path codec.
    pub fn main_line_source(&self, index: usize, count: usize) -> Result<Option<LineSource>> {
        let (elements, _) =
            self.main_plot_path(index, [0., 1., 0., 1.], [0., 1., 1., -1.], None)?;
        Ok(LineSource::from_elements(elements, count))
    }
}

impl LineSource {
    fn from_elements(elements: Vec<(i32, [f64; 2])>, count: usize) -> Option<Self> {
        let len = elements.len();
        if !(2..=count).contains(&len) || elements[0].0 != 0 {
            return None;
        }
        let mut x = Vec::with_capacity(len);
        let mut y = Vec::with_capacity(len);
        let mut breaks = Vec::new();
        let mut ordered = true;
        let mut backwards_run = false;
        for (index, (kind, [px, py])) in elements.into_iter().enumerate() {
            if !matches!(kind, 0 | 1) || !px.is_finite() || !py.is_finite() {
                return None;
            }
            if index > 0 && kind == 0 {
                breaks.push(index as isize);
            }
            if x.last().is_some_and(|&previous| previous > px) {
                ordered = false;
                backwards_run |= kind == 1;
            }
            x.push(px);
            y.push(py);
        }
        let block_bounds = (!ordered).then(|| block_bounds(&x));
        let y_bounds = (!ordered).then(|| bounds(&y));
        Some(Self {
            x,
            y,
            breaks,
            ordered,
            backwards_run,
            block_bounds,
            y_bounds,
        })
    }
}

fn bounds(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .copied()
        .fold((values[0], values[0]), |(low, high), value| {
            (low.min(value), high.max(value))
        })
}

fn block_bounds(x: &[f64]) -> (Vec<f64>, Vec<f64>) {
    // Include the adjacent endpoints to retain segments that cross block seams.
    (0..x.len())
        .step_by(BLOCK_SIZE)
        .map(|start| {
            let left = start.saturating_sub(1);
            let right = (start + BLOCK_SIZE + 1).min(x.len());
            bounds(&x[left..right])
        })
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_x_reset_at_gap_from_a_backwards_segment() {
        let mut points = vec![(0, [3., -1.]), (1, [4., 1.]), (0, [1., 2.]), (1, [2., 0.])];
        let source = LineSource::from_elements(points.clone(), 4).unwrap();
        assert_eq!(source.breaks, [2]);
        assert!(!source.ordered);
        assert!(!source.backwards_run);
        assert_eq!(source.y_bounds, Some((-1., 2.)));
        points[3].1[0] = 0.;
        assert!(
            LineSource::from_elements(points.clone(), 4)
                .unwrap()
                .backwards_run
        );
        assert!(LineSource::from_elements(points, 3).is_none());
    }

    #[test]
    fn block_ranges_cover_both_endpoints_at_a_seam() {
        let mut x: Vec<_> = (0..257).map(f64::from).collect();
        x[256] = -6.;
        let (low, high) = block_bounds(&x);
        assert_eq!(low, [-6., -6.]);
        assert_eq!(high, [255., 255.]);
    }
}
