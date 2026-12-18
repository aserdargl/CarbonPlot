use crate::coordinates::CurveProjection;

pub fn grouped_widths(projection: &CurveProjection, slots: usize) -> [f64; 2] {
    let slot_px = (projection.screen_x(1.) - projection.screen_x(0.)).abs();
    let cluster = (slot_px * 0.78).min(projection.viewport[2] * 0.65).max(8.);
    [cluster, (cluster / slots.max(1) as f64).max(3.)]
}

pub fn grouped_bar(
    projection: &CurveProjection,
    [cluster, bar]: [f64; 2],
    slot: usize,
    baseline: f64,
    margin: f64,
    [category, value]: [f64; 2],
) -> Option<([f64; 4], f64, f64)> {
    let [left, _, width, _] = projection.viewport;
    let center = projection.screen_x(category) - cluster * 0.5 + (slot as f64 + 0.5) * bar;
    if center + margin < left || center - margin > left + width {
        return None;
    }
    let top = projection.screen_y(projection.axis_y(value)?);
    let rect = rect(center - bar * 0.46, (bar * 0.92).max(2.), top, baseline);
    Some((rect, center, top))
}

fn rect(left: f64, width: f64, first: f64, second: f64) -> [f64; 4] {
    // Keep Python min's first argument for ties and NaNs.
    let top = if second < first { second } else { first };
    [left, top, width, (first - second).abs().max(1.5)]
}

pub struct StackedBars {
    projection: CurveProjection,
    width: f64,
    positive: Vec<f64>,
    negative: Vec<f64>,
}

impl StackedBars {
    pub fn new(projection: CurveProjection, categories: usize) -> Self {
        let slot_px = (projection.screen_x(1.) - projection.screen_x(0.)).abs();
        Self {
            projection,
            width: (slot_px * 0.58).min(64.).max(8.),
            positive: vec![0.; categories],
            negative: vec![0.; categories],
        }
    }

    pub fn bar(&mut self, category: i64, value: f64) -> Option<[f64; 4]> {
        let category = usize::try_from(category).ok()?;
        let totals = if value >= 0. {
            &mut self.positive
        } else {
            &mut self.negative
        };
        let total = totals.get_mut(category)?;
        let previous = *total;
        *total += value;
        let left = self.projection.screen_x(category as f64) - self.width * 0.5;
        Some(rect(
            left,
            self.width,
            self.projection.screen_y(previous),
            self.projection.screen_y(*total),
        ))
    }

    pub fn positive_totals(&self) -> &[f64] {
        &self.positive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grouped_layout_clips_to_viewport_and_stacks_accumulate_by_sign() {
        let projection = CurveProjection {
            viewport: [10., 100., 100., 80.],
            domain: [0., 2., -4., 4.],
            log_axes: [false, false],
            reversed: [false, false],
            y_break: None,
        };
        let widths = grouped_widths(&projection, 2);
        assert_eq!(widths, [39., 19.5]);
        let (group, center, top) = grouped_bar(&projection, widths, 1, 60., 5., [1., -2.]).unwrap();
        assert_eq!(center, 69.75);
        assert_eq!(top, 80.);
        assert_eq!(group[1], 60.);
        assert_eq!(group[3], 20.);
        assert!(grouped_bar(&projection, widths, 1, 60., 5., [4., 1.]).is_none());

        let mut stack = StackedBars::new(projection, 2);
        assert_eq!(stack.bar(0, 1.).unwrap()[3], 10.);
        assert_eq!(stack.bar(0, -3.).unwrap()[1], 60.);
        assert_eq!(stack.bar(0, 2.).unwrap()[1], 30.);
        assert_eq!(stack.bar(0, -1.).unwrap()[1], 90.);
        assert!(stack.bar(2, 4.).is_none());
        assert_eq!(stack.positive_totals(), [3., 0.]);
    }
}
