use crate::coordinates::CurveProjection;

pub type Line = [f64; 4];
pub type PointBounds = ([f64; 2], Option<[f64; 2]>, Option<[f64; 2]>);

impl CurveProjection {
    fn error_limits_y(&self, center: f64, [low, high]: [f64; 2]) -> Option<[f64; 2]> {
        let low = if self.log_axes[1] && center > 0.0 {
            1e-12_f64.max(center * 0.05).max(low)
        } else {
            low
        };
        let high = self.screen_y(self.axis_y(high)?);
        let low = self.screen_y(self.axis_y(low)?);
        Some([high, low])
    }

    pub fn confidence_bounds(
        &self,
        [x, y]: [f64; 2],
        bounds: [f64; 2],
    ) -> Option<([f64; 2], [f64; 2])> {
        let x = self.screen_x(self.axis_x(x)?);
        let [high, low] = self.error_limits_y(y, bounds)?;
        Some(([x, high], [x, low]))
    }

    pub fn vertical_error_lines(
        &self,
        x: f64,
        y: f64,
        bounds: [f64; 2],
        half_cap: f64,
    ) -> Option<[Line; 3]> {
        let [high, low] = self.error_limits_y(y, bounds)?;
        Some([
            [x, high, x, low],
            [x - half_cap, high, x + half_cap, high],
            [x - half_cap, low, x + half_cap, low],
        ])
    }

    pub fn curve_error_lines(
        &self,
        points: &[PointBounds],
        reverse_clip: bool,
    ) -> Result<Vec<Line>, &'static str> {
        const CAP: f64 = 3.6;
        let mut lines = Vec::new();
        for &([x, y], x_bounds, y_bounds) in points {
            let Some(axis_x) = self.axis_x(x) else {
                continue;
            };
            if let (Some([low, high]), Some(axis_y)) = (x_bounds, self.axis_y(y)) {
                let cap_at_low = !self.log_axes[0] || low > 0.;
                let [left, _, width, _] = self.viewport;
                let start = if cap_at_low {
                    self.screen_x(self.axis_x(low).expect("validated logarithmic bound"))
                } else if reverse_clip {
                    left + width
                } else {
                    left
                };
                let end =
                    self.screen_x(self.axis_x(high).ok_or("Invalid logarithmic error bound")?);
                let y = self.screen_y(axis_y);
                lines.push([start, y, end, y]);
                if cap_at_low {
                    lines.push([start, y - CAP, start, y + CAP]);
                }
                lines.push([end, y - CAP, end, y + CAP]);
            }
            if let Some(bounds) = y_bounds {
                if let Some(vertical) =
                    self.vertical_error_lines(self.screen_x(axis_x), y, bounds, CAP)
                {
                    lines.extend(vertical);
                }
            }
        }
        Ok(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logarithmic_error_lines_clip_the_lower_x_without_its_cap() {
        let projection = CurveProjection {
            viewport: [10., 100., 20., 40.],
            domain: [0., 2., 0., 2.],
            log_axes: [true, true],
            reversed: [true, false],
            y_break: None,
        };
        let lines = projection
            .curve_error_lines(&[([10., 10.], Some([-1., 100.]), Some([1., 100.]))], true)
            .unwrap();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], [30., 80., 10., 80.]);
        assert_eq!(lines[2], [20., 60., 20., 100.]);
        assert_eq!(
            projection.confidence_bounds([10., 10.], [1., 100.]),
            Some(([20., 60.], [20., 100.]))
        );
    }
}
