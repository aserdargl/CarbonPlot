// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/plot_distribution.rs:5-203
// Source file SHA-256: 219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3
// Boundary-only adaptations: pub(crate) -> pub; geometry Result error -> crate::Error.
const KDE_POINTS: usize = 100;
const WHISKER_IQR: f64 = 1.5;
const VIOLIN_HALF_WIDTH: f64 = 0.25;

struct Distribution {
    values: Vec<f64>,
    summary: [f64; 6], // mean, q1, median, q3, lower whisker, upper whisker
    outliers: Vec<f64>,
    coordinates: Vec<f64>,
    density: Vec<f64>,
    outline: Vec<(f64, f64)>,
    segments: Vec<(f64, f64)>,
}

pub fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let index = (sorted.len() - 1) as f64 * fraction;
    let low = index.floor() as usize;
    let high = (low + 1).min(sorted.len() - 1);
    let weight = index - low as f64;
    let difference = sorted[high] - sorted[low];
    if weight >= 0.5 {
        sorted[high] - difference * (1.0 - weight)
    } else {
        sorted[low] + difference * weight
    }
}

fn statistics(values: Vec<f64>) -> Distribution {
    let values: Vec<_> = values.into_iter().filter(|v| v.is_finite()).collect();
    let mut result = Distribution {
        values,
        summary: [f64::NAN; 6],
        outliers: vec![],
        coordinates: vec![],
        density: vec![],
        outline: vec![],
        segments: vec![],
    };
    if result.values.is_empty() {
        return result;
    }
    let mut sorted = result.values.clone();
    sorted.sort_by(f64::total_cmp);
    let q1 = percentile(&sorted, 0.25);
    let median = percentile(&sorted, 0.5);
    let q3 = percentile(&sorted, 0.75);
    let spread = WHISKER_IQR * (q3 - q1);
    let low = sorted
        .iter()
        .copied()
        .find(|v| *v >= q1 - spread)
        .unwrap_or(q1)
        .min(q1);
    let high = sorted
        .iter()
        .copied()
        .rev()
        .find(|v| *v <= q3 + spread)
        .unwrap_or(q3)
        .max(q3);
    result.summary = [
        result.values.iter().sum::<f64>() / result.values.len() as f64,
        q1,
        median,
        q3,
        low,
        high,
    ];
    result
        .outliers
        .extend(result.values.iter().copied().filter(|v| *v < low));
    result
        .outliers
        .extend(result.values.iter().copied().filter(|v| *v > high));
    result
}

fn segment(points: &mut Vec<(f64, f64)>, from: (f64, f64), to: (f64, f64)) {
    points.extend([from, to, (f64::NAN, f64::NAN)]);
}

fn box_geometry(result: &mut Distribution, count: usize) {
    let [_, q1, median, q3, low, high] = result.summary;
    let width = (0.15 * count.saturating_sub(1) as f64).clamp(0.15, 0.5);
    let half = width / 2.0;
    result.outline = vec![
        (-half, q1),
        (half, q1),
        (half, q3),
        (-half, q3),
        (-half, q1),
    ];
    for (a, b) in [
        ((0., low), (0., q1)),
        ((0., q3), (0., high)),
        ((-half / 2., low), (half / 2., low)),
        ((-half / 2., high), (half / 2., high)),
        ((-half, median), (half, median)),
    ] {
        segment(&mut result.segments, a, b);
    }
}

fn violin_geometry(result: &mut Distribution) -> Result<(), &'static str> {
    let mut sorted = result.values.clone();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    result.summary[2] = if sorted.len() % 2 == 1 {
        sorted[middle]
    } else {
        (sorted[middle - 1] + sorted[middle]) / 2.
    };
    let min = result.values.iter().copied().fold(f64::INFINITY, f64::min);
    let max = result
        .values
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let step = (max - min) / (KDE_POINTS - 1) as f64;
    result.coordinates = (0..KDE_POINTS).map(|i| min + i as f64 * step).collect();
    result.coordinates[KDE_POINTS - 1] = max;
    if min == max {
        result.density = result
            .coordinates
            .iter()
            .map(|v| if *v == min { 1. } else { 0. })
            .collect();
    } else {
        let mean = result.summary[0];
        let n = result.values.len() as f64;
        let variance = result
            .values
            .iter()
            .map(|v| (v - mean).powi(2))
            .sum::<f64>()
            / (n - 1.);
        let covariance = variance * n.powf(-0.4);
        if covariance <= 0. {
            return Err("Violin KDE covariance is singular");
        }
        let normalization = (2. * std::f64::consts::PI * covariance).sqrt() * n;
        result.density = result
            .coordinates
            .iter()
            .map(|point| {
                result
                    .values
                    .iter()
                    .map(|v| (-0.5 * (v - point).powi(2) / covariance).exp())
                    .sum::<f64>()
                    / normalization
            })
            .collect();
    }
    let peak = if result.density.iter().any(|v| v.is_nan()) {
        f64::NAN
    } else {
        result.density.iter().copied().fold(0., f64::max)
    };
    let side: Vec<_> = result
        .coordinates
        .iter()
        .zip(&result.density)
        .map(|(y, d)| (VIOLIN_HALF_WIDTH * d / peak, *y))
        .collect();
    result.outline.extend(side.iter().map(|(x, y)| (-x, *y)));
    result.outline.extend(side.into_iter().rev());
    result.outline.push(result.outline[0]);
    for y in [min, max, result.summary[0], result.summary[2]] {
        segment(
            &mut result.segments,
            (-VIOLIN_HALF_WIDTH / 2., y),
            (VIOLIN_HALF_WIDTH / 2., y),
        );
    }
    segment(&mut result.segments, (0., min), (0., max));
    Ok(())
}

/// Prepare finite-observation statistics without modifying source data.
pub fn geometry_json(
    values: &[f64],
    violin: bool,
    count: usize,
) -> Result<serde_json::Value, crate::Error> {
    let mut result = statistics(values.to_vec());
    if !result.values.is_empty() {
        if violin {
            violin_geometry(&mut result).map_err(|s| crate::Error::Distribution(s.into()))?;
        } else {
            box_geometry(&mut result, count);
        }
    }
    Ok(
        serde_json::json!({"count": result.values.len(), "summary": result.summary,
        "outline": result.outline, "segments": result.segments, "outliers": result.outliers,
        "coordinates": result.coordinates, "density": result.density}),
    )
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/plot_distribution.rs:246-271
// Source file SHA-256: 219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linear_quartiles_and_original_outlier_order() {
        let result = statistics(vec![100., 2., 1., 3., 4., 5., -100., f64::NAN]);
        assert_eq!(&result.summary[1..4], &[1.5, 3., 4.5]);
        assert_eq!(&result.summary[4..], &[1., 5.]);
        assert_eq!(result.outliers, vec![-100., 100.]);
    }
    #[test]
    fn empty_constant_and_nonfinite_kde_policies() {
        assert!(statistics(vec![f64::NAN]).values.is_empty());
        let mut result = statistics(vec![7.]);
        violin_geometry(&mut result).unwrap();
        assert_eq!(result.coordinates, vec![7.; KDE_POINTS]);
        assert_eq!(result.density, vec![1.; KDE_POINTS]);
        let mut nonfinite = statistics(vec![1., f64::INFINITY]);
        violin_geometry(&mut nonfinite).unwrap();
        assert_eq!(nonfinite.values, vec![1.]);
        assert_eq!(nonfinite.density, vec![1.; KDE_POINTS]);
        assert!(statistics(vec![f64::NAN, f64::INFINITY, f64::NEG_INFINITY])
            .values
            .is_empty());
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    #[test]
    fn singular_covariance_preserves_error_text() {
        let error = geometry_json(&[0.0, f64::from_bits(1)], true, 1).unwrap_err();
        assert_eq!(
            error,
            crate::Error::Distribution("Violin KDE covariance is singular".into())
        );
        assert_eq!(error.to_string(), "Violin KDE covariance is singular");
    }

    #[test]
    fn gaps_empty_and_singleton_geometry() {
        for values in [&[][..], &[f64::NAN, f64::INFINITY, f64::NEG_INFINITY]] {
            for violin in [false, true] {
                let json = geometry_json(values, violin, 0).unwrap();
                assert_eq!(json["count"], 0);
                assert_eq!(
                    json["summary"],
                    serde_json::json!([null, null, null, null, null, null])
                );
                assert_eq!(json["outline"], serde_json::json!([]));
            }
        }
        for violin in [false, true] {
            let clean = geometry_json(&[7.0], violin, 1).unwrap();
            assert_eq!(
                clean,
                geometry_json(&[f64::NAN, 7.0, f64::INFINITY], violin, 1).unwrap()
            );
            assert_eq!(clean["count"], 1);
            assert_eq!(
                clean["outline"].as_array().unwrap().len(),
                if violin { 201 } else { 5 }
            );
        }
    }
    #[test]
    fn signed_zero_percentile_and_statistics() {
        assert_eq!(percentile(&[-0.0], 0.5).to_bits(), 0.0f64.to_bits());
        let result = statistics(vec![-0.0]);
        assert_eq!(result.values[0].to_bits(), (-0.0f64).to_bits());
        assert_eq!(result.summary[2].to_bits(), 0.0f64.to_bits());
        assert_eq!(result.summary[0].to_bits(), (-0.0f64).to_bits());
    }
    #[test]
    #[should_panic]
    fn empty_percentile_retains_nonempty_precondition() {
        percentile(&[], 0.5);
    }
}
