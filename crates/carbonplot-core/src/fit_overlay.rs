use crate::coordinates::CurveProjection;
use std::collections::{BTreeSet, HashMap};

pub fn routes(
    series: &[String],
    fits: &[(String, i64)],
    only: Option<&BTreeSet<String>>,
    exclude: Option<&BTreeSet<String>>,
) -> Vec<(usize, i64)> {
    let series: HashMap<_, _> = series
        .iter()
        .enumerate()
        .map(|(index, name)| (name.as_str(), index as i64))
        .collect();
    fits.iter()
        .enumerate()
        .filter_map(|(index, (name, fallback))| {
            if only.is_some_and(|allowed| !allowed.contains(name))
                || exclude.is_some_and(|excluded| excluded.contains(name))
            {
                return None;
            }
            Some((
                index,
                series.get(name.as_str()).copied().unwrap_or(*fallback),
            ))
        })
        .collect()
}

pub fn annotation_lines(
    series: &[(String, String)],
    fits: &[(String, i64, String, f64)],
) -> Vec<(i64, String)> {
    let series: HashMap<_, _> = series
        .iter()
        .enumerate()
        .map(|(index, (name, display))| (name.as_str(), (index as i64, display.as_str())))
        .collect();
    fits.iter()
        .take(6)
        .map(|(name, fallback, equation, r2)| {
            let (index, display) = series
                .get(name.as_str())
                .copied()
                .unwrap_or((*fallback, name));
            let quality = if r2.is_nan() {
                "nan".to_owned()
            } else {
                format!("{r2:.4}")
            };
            (index, format!("{display}: {equation}  (R²={quality})"))
        })
        .collect()
}

pub fn segments(projection: &CurveProjection, points: Vec<[f64; 2]>) -> Vec<Vec<[f64; 2]>> {
    let mut segments = Vec::new();
    let mut segment = Vec::new();
    for [x, y] in points {
        let axis = projection
            .axis_x(x)
            .zip(projection.axis_y(y).filter(|value| value.is_finite()));
        if let Some((x, y)) = axis {
            segment.push([projection.screen_x(x), projection.screen_y(y)]);
        } else if segment.len() >= 2 {
            segments.push(std::mem::take(&mut segment));
        } else {
            segment.clear();
        }
    }
    if segment.len() >= 2 {
        segments.push(segment);
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_overlay_preserves_route_order_and_splits_at_logarithmic_omissions() {
        let names = ["A".into(), "B".into(), "A".into()];
        let fits = [("A".into(), 8), ("B".into(), 9), ("Other".into(), 7)];
        assert_eq!(
            routes(&names, &fits, None, Some(&BTreeSet::from(["B".into()]))),
            [(0, 2), (2, 7)]
        );
        assert_eq!(
            annotation_lines(
                &[("A".into(), "Display".into())],
                &[("A".into(), 9, "y = x".into(), 0.125)]
            ),
            [(0, "Display: y = x  (R²=0.1250)".into())]
        );
        let projection = CurveProjection {
            viewport: [10., 100., 20., 40.],
            domain: [0., 2., 0., 2.],
            log_axes: [true, true],
            reversed: [false, false],
            y_break: None,
        };
        let points = vec![
            [1., 1.],
            [10., 10.],
            [10., 0.],
            [10., 10.],
            [0., 10.],
            [10., 10.],
            [100., 100.],
            [100., f64::INFINITY],
        ];
        assert_eq!(
            segments(&projection, points),
            [vec![[10., 100.], [20., 80.]], vec![[20., 80.], [30., 60.]]]
        );
    }
}
