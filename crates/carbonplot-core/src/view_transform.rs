//! Full-resolution, display-only mappings for Cartesian curves.
use realfft::RealFftPlanner;
use serde_json::{json, Value};

type Point = Option<[f64; 2]>;

const WELCH_SEGMENT_LENGTH: usize = 256;
pub const VIEW_TRANSFORM_PLOT_TYPES: [i64; 5] = [0, 1, 2, 7, 8];
pub const VIEW_TRANSFORM_MODES: [&str; 4] = ["fft", "welch_psd", "derivative", "phase"];

#[derive(Default)]
pub(crate) struct ViewTransform {
    mode: &'static str,
    subtract_mean: bool,
    log_x: bool,
    log_y: bool,
}

impl ViewTransform {
    pub(crate) fn from_config(config: &Value) -> Self {
        if !config["plot_type"]
            .as_i64()
            .is_some_and(|kind| VIEW_TRANSFORM_PLOT_TYPES.contains(&kind))
        {
            return Self::default();
        }
        let mapping = &config["carbon_view_transform"];
        let mode = VIEW_TRANSFORM_MODES
            .into_iter()
            .find(|&mode| Some(mode) == mapping["mode"].as_str())
            .unwrap_or("original");
        Self {
            mode,
            subtract_mean: mapping["subtract_mean"] == true,
            log_x: mapping["log_x"] == true,
            log_y: mapping["log_y"] == true,
        }
    }

    pub(crate) fn active(&self) -> bool {
        VIEW_TRANSFORM_MODES.contains(&self.mode)
            || self.subtract_mean
            || self.log_x
            || self.log_y
    }

    pub(crate) fn titles(&self, x: Value, y: Value, turkish: bool) -> (Value, Value) {
        if !self.active() {
            return (x, y);
        }
        let (x, y) = (x.as_str().unwrap_or("X"), y.as_str().unwrap_or("Y"));
        let derivative = || format!("Δ{y} / Δ{x}");
        let frequency = || {
            format!(
                "{} (1 / {x})",
                if turkish { "Frekans" } else { "Frequency" }
            )
        };
        let (mut a, mut b) = match self.mode {
            "fft" => (frequency(), format!("|FFT({y})|")),
            "welch_psd" => (frequency(), format!("PSD · ({y})² · ({x})")),
            "derivative" => (x.to_owned(), derivative()),
            "phase" => (y.to_owned(), derivative()),
            _ if self.subtract_mean => (
                x.to_owned(),
                format!("{y} − {}", if turkish { "ortalama" } else { "mean" }),
            ),
            _ => (x.to_owned(), y.to_owned()),
        };
        if self.log_x {
            a = format!("log₁₀({a})");
        }
        if self.log_y {
            b = format!("log₁₀({b})");
        }
        (json!(a), json!(b))
    }

    fn apply(&self, mut points: Vec<Point>, turkish: bool) -> Result<Vec<Point>, &'static str> {
        if self.subtract_mean && matches!(self.mode, "original" | "fft") {
            let center = crate::numeric::mean(points.iter().flatten().map(|point| point[1]));
            for point in points.iter_mut().flatten() {
                point[1] -= center;
            }
        }
        points = match self.mode {
            "fft" => spectrum(points)?,
            "welch_psd" => welch_spectrum(points, self.subtract_mean, turkish)?,
            "derivative" | "phase" => points
                .windows(2)
                .map(|pair| {
                    let [Some([x0, y0]), Some([x1, y1])] = pair else {
                        return None;
                    };
                    let interval = x1 - x0;
                    if interval == 0. || !interval.is_finite() {
                        return None;
                    }
                    let x = if self.mode == "phase" { *y0 } else { *x0 };
                    Some([x, (y1 - y0) / interval])
                })
                .collect(),
            _ => points,
        };
        Ok(points
            .into_iter()
            .map(|point| {
                let [mut x, mut y] = point?;
                if self.log_x {
                    x = x.log10();
                }
                if self.log_y {
                    y = y.log10();
                }
                (x.is_finite() && y.is_finite()).then_some([x, y])
            })
            .collect())
    }
}

fn welch_spectrum(
    points: Vec<Point>,
    subtract_mean: bool,
    turkish: bool,
) -> Result<Vec<Point>, &'static str> {
    let translate = |tr, en| if turkish { tr } else { en };
    let mut samples = points
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| {
            translate(
                "Welch PSD için sonlu ve kesintisiz X ve Y verileri gerekir.",
                "Welch PSD requires finite X and Y without gaps.",
            )
        })?;
    if samples.len() < 2 {
        return Err(translate(
            "Welch PSD için en az iki örnek gerekir.",
            "Welch PSD requires at least two samples.",
        ));
    }
    let last = samples.len() - 1;
    if samples[0][0] > samples[last][0] {
        samples.reverse();
    }
    let first_x = samples[0][0];
    let last_x = samples[last][0];
    let span = last_x - first_x;
    let spacing = span / last as f64;
    // Permit representation error at a large X origin, capped relative to the interval.
    let tolerance = (spacing * 1e-8)
        .max(first_x.abs().max(last_x.abs()) * f64::EPSILON)
        .min(spacing * 0.125);
    let grid_tolerance = tolerance + span * (4. * f64::EPSILON);
    if !spacing.is_finite()
        || spacing <= 0.0
        || samples.windows(2).any(|pair| {
            let delta = pair[1][0] - pair[0][0];
            delta <= 0.0 || (delta - spacing).abs() > tolerance
        })
        || samples.iter().enumerate().any(|(index, point)| {
            ((point[0] - first_x) - index as f64 * spacing).abs() > grid_tolerance
        })
    {
        return Err(translate(
            "Welch PSD için X örnekleri eşit aralıklı ve kesin monoton olmalıdır.",
            "Welch PSD requires uniformly spaced, strictly monotonic X.",
        ));
    }

    let length = samples.len().min(WELCH_SEGMENT_LENGTH);
    let hop = length / 2;
    let last_start = samples.len() - length;
    // The final complete window includes the end of the measured record.
    let starts = (0..=last_start)
        .step_by(hop)
        .chain((last_start % hop != 0).then_some(last_start));
    let window: Vec<_> = (0..length)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / length as f64).cos())
        .collect();
    let window_energy = window.iter().map(|weight| weight * weight).sum::<f64>();
    let root_density_scale =
        spacing.sqrt() / (window_energy * starts.clone().count() as f64).sqrt();
    let plan = RealFftPlanner::new().plan_fft_forward(length);
    let mut signal = plan.make_input_vec();
    let mut bins = plan.make_output_vec();
    let mut scratch = plan.make_scratch_vec();
    let mut density = vec![0.; bins.len()];
    for start in starts {
        let segment = &samples[start..start + length];
        let reference = if subtract_mean { segment[0][1] } else { 0. };
        // Subtract the reference before scaling to preserve small variations at large offsets.
        // Opposite-sign extremes can only be subtracted safely after scaling.
        let amplitude = segment
            .iter()
            .map(|point| point[1].abs())
            .fold(f64::MIN_POSITIVE, f64::max);
        let values = segment.iter().map(|point| {
            let delta = point[1] - reference;
            if delta.is_finite() {
                delta / amplitude
            } else {
                point[1] / amplitude - reference / amplitude
            }
        });
        let center = if subtract_mean {
            crate::numeric::mean(values.clone())
        } else {
            0.
        };
        for ((out, value), weight) in signal.iter_mut().zip(values).zip(&window) {
            *out = (value - center) * weight;
        }
        plan.process_with_scratch(&mut signal, &mut bins, &mut scratch)
            .map_err(|_| {
                translate(
                    "Welch PSD hesabı tamamlanamadı.",
                    "Welch PSD failed to process the series.",
                )
            })?;
        for (sum, bin) in density.iter_mut().zip(&bins) {
            let root_density = bin.norm() * root_density_scale * amplitude;
            *sum += root_density * root_density;
        }
    }
    density
        .into_iter()
        .enumerate()
        .map(|(index, mut power)| {
            // Fold negative frequencies into their partners, except DC and an even-length Nyquist.
            if index != 0 && index * 2 != length {
                power *= 2.;
            }
            let frequency = (index as f64 / length as f64) / spacing;
            if frequency.is_finite() && power.is_finite() {
                Ok(Some([frequency, power]))
            } else {
                Err(translate(
                    "Welch PSD sonucu sonlu sayı aralığının dışında.",
                    "Welch PSD result is outside the finite numerical range.",
                ))
            }
        })
        .collect()
}

fn spectrum(points: Vec<Point>) -> Result<Vec<Point>, &'static str> {
    let mut samples = points
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or("FFT requires finite X and Y without gaps.")?;
    let n = samples.len();
    if n < 2 {
        return Ok(samples
            .first()
            .map(|sample| Some([0., sample[1].abs()]))
            .into_iter()
            .collect());
    }
    if samples[0][0] > samples[n - 1][0] {
        samples.reverse();
    }
    if !samples.windows(2).all(|pair| pair[0][0] < pair[1][0]) {
        return Err("FFT requires strictly monotonic X without duplicate coordinates.");
    }
    let (start, end) = (samples[0][0], samples[n - 1][0]);
    let span = end - start;
    let spacing = span / (n - 1) as f64;
    let period = n as f64 * spacing;
    if !period.is_finite() || period <= 0. {
        return Err("FFT sampling interval is outside the finite range.");
    }
    let first_step = samples[1][0] - start;
    let uniform = samples
        .windows(2)
        .all(|pair| ((pair[1][0] - pair[0][0]) - first_step).abs() <= first_step / 1000.);
    let mut signal: Vec<f64> = if uniform {
        samples.iter().map(|point| point[1]).collect()
    } else {
        let mut interval = 0;
        (0..n)
            .map(|index| {
                let x = crate::numeric::lerp(start, end, index as f64 / (n - 1) as f64);
                while interval + 2 < n && samples[interval + 1][0] < x {
                    interval += 1;
                }
                let ([a, ya], [b, yb]) = (samples[interval], samples[interval + 1]);
                crate::numeric::lerp(ya, yb, (x - a) / (b - a))
            })
            .collect()
    };
    let plan = RealFftPlanner::new().plan_fft_forward(n);
    let mut output = plan.make_output_vec();
    plan.process(&mut signal, &mut output)
        .map_err(|_| "FFT failed to process the series.")?;
    Ok(output
        .into_iter()
        .enumerate()
        .map(|(index, bin)| Some([index as f64 / period, (bin / n as f64).norm()]))
        .collect())
}

pub(crate) fn prepare_request(mut request: Value) -> Result<Value, String> {
    let transform = ViewTransform::from_config(&request["config"]);
    let turkish = request["language"] == "TR";
    if !transform.active() {
        return Ok(request);
    }
    let entries = request["entries"]
        .as_array_mut()
        .ok_or("Expected main graph series")?;
    for entry in entries {
        if entry["z"].is_array()
            || !matches!(entry["kind"].as_str(), None | Some("series"))
            || entry["force_error_bars"] == true
        {
            return Err("View transforms require 2D curves without error or band series.".into());
        }
        let x = entry["x"].as_array().ok_or("Expected X coordinates")?;
        let y = entry["y"].as_array().ok_or("Expected Y coordinates")?;
        if x.len() != y.len() {
            return Err("Main graph XY lengths differ".into());
        }
        let pairs = x
            .iter()
            .zip(y)
            .map(|(a, b)| a.as_f64().zip(b.as_f64()).map(|(x, y)| [x, y]))
            .collect();
        let mapped = transform
            .apply(pairs, turkish)
            .map_err(|error| format!("{}: {error}", entry["name"].as_str().unwrap_or("Series")))?;
        let x: Vec<_> = mapped.iter().map(|point| point.map(|[x, _]| x)).collect();
        let y: Vec<_> = mapped.iter().map(|point| point.map(|[_, y]| y)).collect();
        entry["x"] = json!(x);
        entry["y"] = json!(y);
        entry["indices"] = json!([]);
        entry["x_err"] = Value::Null;
        entry["y_err"] = Value::Null;
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derivative_and_phase_keep_left_sample_positions_and_gaps() {
        let points = vec![
            Some([0., 2.]),
            Some([1., 4.]),
            Some([1., 7.]),
            None,
            Some([4., 9.]),
        ];
        for (mode, x) in [("derivative", 0.), ("phase", 2.)] {
            let result = ViewTransform {
                mode,
                ..ViewTransform::default()
            }
            .apply(points.clone(), false)
            .unwrap();
            assert_eq!(result, vec![Some([x, 2.]), None, None, None]);
        }
    }

    #[test]
    fn spectrum_matches_normalization_resampling_and_preserves_invalid_input() {
        let points = vec![
            Some([0., 2.]),
            Some([0.5, 2.5]),
            Some([1., 3.]),
            Some([3., 5.]),
        ];
        let bins = spectrum(points.clone()).unwrap();
        let rev = spectrum(points.into_iter().rev().collect()).unwrap();
        assert_eq!(bins, rev);
        assert_eq!(bins[0], Some([0., 3.5]));
        assert!((bins[1].unwrap()[1] - 0.5_f64.sqrt()).abs() < 1e-14);
        assert_eq!(bins[2], Some([0.5, 0.5]));
        assert!(spectrum(vec![None, Some([2., 4.])]).is_err());
        assert!(spectrum(vec![Some([1., 2.]), Some([1., 4.])]).is_err());
    }

    #[test]
    fn welch_tracks_dc_nyquist_and_an_odd_length_highest_bin() {
        // At two samples per window the periodic Hann weights are [0, 1].
        let pair = vec![Some([0., 2.]), Some([0.5, 4.])];
        let power = welch_spectrum(pair.clone(), false, false).unwrap();
        for (index, [frequency, density]) in power.into_iter().flatten().enumerate() {
            assert_eq!(frequency, index as f64);
            assert!((density - 8.).abs() < 1e-14);
        }
        for point in welch_spectrum(pair, true, false)
            .unwrap()
            .into_iter()
            .flatten()
        {
            assert!((point[1] - 0.5).abs() < 1e-14);
        }
        let odd = welch_spectrum(
            vec![Some([0., 1.]), Some([1., 1.]), Some([2., 1.])],
            false,
            false,
        )
        .unwrap();
        assert!((odd[0].unwrap()[1] - 2.).abs() < 1e-14);
        assert!((odd[1].unwrap()[1] - 1.).abs() < 1e-14);
    }

    #[test]
    fn welch_accepts_descending_and_large_origin_grids_and_rejects_jitter() {
        let samples: Vec<_> = (0..300)
            .map(|i| Some([1e12 + i as f64 * 0.01, (i as f64).sin()]))
            .collect();
        let forward = welch_spectrum(samples.clone(), false, false).unwrap();
        let backward = welch_spectrum(samples.into_iter().rev().collect(), false, false).unwrap();
        assert_eq!(forward, backward);
        assert!(welch_spectrum(
            vec![Some([0., 1.]), Some([0.2, 1.]), Some([1., 1.])],
            false,
            true
        )
        .unwrap_err()
        .contains("eşit aralıklı"));
        assert!(welch_spectrum(vec![None, Some([1., 1.])], false, false).is_err());
        assert!(welch_spectrum(vec![Some([0., 1.])], false, false).is_err());
        let rate_change = (0..=1000)
            .map(|i| {
                Some([
                    1e15 + f64::from(i.min(500)) * 0.875 + f64::from((i - 500).max(0)) * 1.125,
                    1.,
                ])
            })
            .collect();
        assert!(welch_spectrum(rate_change, false, false).is_err());
    }

    #[test]
    fn welch_detrends_one_ulp_signal_without_false_dc() {
        let samples = (0..256)
            .map(|i| Some([f64::from(i), 1e15 + f64::from(i % 2) * 0.125]))
            .collect();
        let power = welch_spectrum(samples, true, false).unwrap();
        assert!(power[0].unwrap()[1] < 1e-28);
        assert!((power[128].unwrap()[1] - 2. / 3.).abs() < 1e-14);
    }

    #[test]
    fn log_mapping_leaves_gaps_and_mean_preserves_finite_samples() {
        let points = vec![Some([0., 0.]), Some([10., 100.]), None, Some([100., 10.])];
        let log = ViewTransform {
            log_x: true,
            log_y: true,
            ..ViewTransform::default()
        };
        assert_eq!(
            log.apply(points, false).unwrap(),
            vec![None, Some([1., 2.]), None, Some([2., 1.])]
        );
        let mean = ViewTransform {
            mode: "original",
            subtract_mean: true,
            ..ViewTransform::default()
        };
        assert_eq!(
            mean.apply(vec![Some([1., 4.]), None, Some([3., 8.])], false)
                .unwrap(),
            vec![Some([1., -2.]), None, Some([3., 2.])]
        );
    }
}
