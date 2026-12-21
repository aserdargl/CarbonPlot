// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/accurate_numeric.rs:8-64
// Source file SHA-256: 95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812
pub fn compensated(values: impl Iterator<Item = f64>) -> f64 {
    let (mut sum, mut correction) = (0.0_f64, 0.0);
    for value in values {
        if !value.is_finite() || !sum.is_finite() {
            sum += value;
            correction = 0.0;
            continue;
        }
        if sum.is_finite()
            && value.is_finite()
            && sum.is_sign_negative() == value.is_sign_negative()
            && sum.abs() > f64::MAX - value.abs()
        {
            return f64::INFINITY.copysign(sum);
        }
        let next = sum + value;
        correction += if sum.abs() >= value.abs() {
            (sum - next) + value
        } else {
            (value - next) + sum
        };
        sum = next;
    }
    sum + correction
}

pub fn mean(values: impl Iterator<Item = f64> + Clone) -> f64 {
    let count = values.clone().count();
    if count == 0 {
        return f64::NAN;
    }
    let sum = compensated(values.clone());
    if sum.is_finite() {
        return sum / count as f64;
    }
    let scale = values.clone().fold(0.0_f64, |a, b| a.max(b.abs()));
    if !scale.is_finite() {
        return sum / count as f64;
    }
    compensated(values.map(|v| v / scale)) / count as f64 * scale
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    if t == 0.0 {
        return a;
    }
    if t == 1.0 {
        return b;
    }
    if a.is_sign_negative() != b.is_sign_negative() {
        a * (1.0 - t) + b * t
    } else if t <= 0.5 {
        a + (b - a) * t
    } else {
        b - (b - a) * (1.0 - t)
    }
}

/// Magnitudes of one or more keep the established absolute tolerances.
/// Smaller data shrinks them, so its unit prefix cannot make it look constant.
pub fn tolerance_scale(magnitude: f64) -> f64 {
    magnitude.abs().min(1.0)
}

/// Whether two coordinates differ by rounding noise only.
pub fn is_flat(lo: f64, hi: f64) -> bool {
    let tolerance = 1e-12 * tolerance_scale(lo.abs().max(hi.abs()));
    (hi - lo).abs() < tolerance.max(f64::MIN_POSITIVE)
}

/// A usable divisor. Only an empty, reversed or subnormal span falls back.
pub fn positive_span(span: f64, fallback: f64) -> f64 {
    if span >= f64::MIN_POSITIVE {
        span
    } else {
        fallback
    }
}

/// Power of two at or below a magnitude under one, otherwise one.
/// Dividing by it is exact and keeps squared residuals representable.
pub fn small_unit(magnitude: f64) -> f64 {
    if magnitude > 0.0 && magnitude < 1.0 {
        f64::from_bits(magnitude.to_bits() & f64::INFINITY.to_bits()).max(f64::MIN_POSITIVE)
    } else {
        1.0
    }
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/accurate_numeric.rs:286-307
// Source file SHA-256: 95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812
// Ported only assertions for the three extracted functions; see PROVENANCE.md.
#[cfg(test)]
mod source_tests {
    use super::*;
    #[test]
    fn finite_scale_and_cancellation() {
        assert_eq!(mean([1e16, 1.0, -1e16].into_iter()), 1.0 / 3.0);
        assert_eq!(mean([1e308, 1e308].into_iter()), 1e308);
        assert_eq!(lerp(-1e308, 1e308, 0.25), -5e307);
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    #[test]
    fn empty_singleton_and_nonfinite() {
        assert_eq!(compensated([].into_iter()).to_bits(), 0.0f64.to_bits());
        assert!(mean([].into_iter()).is_nan());
        for value in [7.0, f64::from_bits(1), -1e308] {
            assert_eq!(compensated([value].into_iter()).to_bits(), value.to_bits());
            assert_eq!(mean([value].into_iter()).to_bits(), value.to_bits());
        }
        assert!(compensated([1.0, f64::NAN, 2.0].into_iter()).is_nan());
        assert!(mean([1.0, f64::NAN, 2.0].into_iter()).is_nan());
        assert_eq!(mean([f64::INFINITY].into_iter()), f64::INFINITY);
        assert!(compensated([f64::INFINITY, f64::NEG_INFINITY].into_iter()).is_nan());
    }
    #[test]
    fn signed_zero_and_lerp_endpoints() {
        assert_eq!(compensated([-0.0].into_iter()).to_bits(), 0.0f64.to_bits());
        assert_eq!(mean([-0.0].into_iter()).to_bits(), 0.0f64.to_bits());
        assert_eq!(lerp(-0.0, 0.0, 0.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(lerp(0.0, -0.0, 1.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(lerp(4.0, f64::NAN, 0.0).to_bits(), 4.0f64.to_bits());
        assert_eq!(lerp(f64::NAN, 4.0, 1.0).to_bits(), 4.0f64.to_bits());
        assert!(lerp(1.0, 2.0, f64::NAN).is_nan());
    }
}

pub(crate) fn format_general(value: f64, precision: usize) -> String {
    let precision = precision.max(1);
    // Round to the requested significant digits before choosing fixed or scientific form.
    let scientific = format!("{:.*e}", precision - 1, value.abs());
    let (mantissa, exponent) = scientific
        .split_once('e')
        .expect("finite scientific format");
    let exponent: i32 = exponent.parse().expect("numeric scientific exponent");
    let mantissa = if mantissa.contains('.') {
        mantissa.trim_end_matches('0').trim_end_matches('.')
    } else {
        mantissa
    };
    let mut text = if value.is_sign_negative() {
        "-".to_owned()
    } else {
        String::new()
    };
    if !(-4..precision as i32).contains(&exponent) {
        let sign = if exponent < 0 { '-' } else { '+' };
        text.push_str(mantissa);
        text.push_str(&format!("e{sign}{:02}", exponent.unsigned_abs()));
        return text;
    }
    let digits = mantissa.replace('.', "");
    let decimal = exponent + 1;
    if decimal <= 0 {
        text.push_str("0.");
        text.extend(std::iter::repeat_n('0', (-decimal) as usize));
        text.push_str(&digits);
    } else {
        let decimal = decimal as usize;
        if decimal >= digits.len() {
            text.push_str(&digits);
            text.extend(std::iter::repeat_n('0', decimal - digits.len()));
        } else {
            text.push_str(&digits[..decimal]);
            text.push('.');
            text.push_str(&digits[decimal..]);
        }
    }
    text
}

pub fn display_value(value: f64, digits: usize) -> String {
    let magnitude = value.abs();
    if !value.is_finite() {
        return "—".into();
    }
    if magnitude >= 1e5 || (magnitude > 0.0 && magnitude < 1e-3) {
        return format_general(value, digits.saturating_sub(1).max(2));
    }
    let rounded = value.round_ties_even();
    let text = if (value - rounded).abs() < 1e-9 {
        (rounded as i64).to_string()
    } else {
        format_general(value, digits)
    };
    if text.contains('e') {
        return text;
    }
    let start = usize::from(text.starts_with('-'));
    let end = text.find('.').unwrap_or(text.len());
    let mut grouped = String::from(&text[..start]);
    for index in start..end {
        if index > start && (end - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(char::from(text.as_bytes()[index]));
    }
    grouped.push_str(&text[end..]);
    grouped
}

#[cfg(test)]
mod display_tests {
    use super::display_value;

    #[test]
    fn display_preserves_grouping_rounding_and_scientific_thresholds() {
        for (value, digits, text) in [
            (f64::NAN, 4, "—"),
            (-0., 0, "0"),
            (12_345.6, 0, "1e+04"),
            (12.5, 2, "12"),
            (13.5, 2, "14"),
            (99_999.999_9, 6, "100,000"),
            (-99_999.999_999_999_99, 9, "-100,000"),
            (0.000999999, 4, "0.001"),
            (f64::from_bits(1), 9, "4.9406565e-324"),
            (1_234_567.89, 9, "1234567.9"),
        ] {
            assert_eq!(display_value(value, digits), text);
        }
    }
}
