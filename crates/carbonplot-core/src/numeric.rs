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
