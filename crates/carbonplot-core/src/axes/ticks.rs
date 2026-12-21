use super::*;
use crate::numeric::tolerance_scale;
pub(super) fn nice_step(span: f64, target_count: usize) -> (f64, u32) {
    let span = if span.is_finite() && span > 0.0 {
        span
    } else {
        1.0
    };
    let rough = span / (target_count.max(2) as f64 - 1.0).max(1.0);
    let exp = rough.log10().floor();
    let base = 10_f64.powf(exp);
    let frac = rough / base;
    let (nice_frac, sub_divs) = if frac <= 1.5 {
        (1.0, 5)
    } else if frac <= 3.2 {
        (2.0, 4)
    } else if frac <= 7.0 {
        (5.0, 5)
    } else {
        (10.0, 5)
    };
    (nice_frac * base, sub_divs)
}

pub fn nice_ticks_with_step(lo: f64, hi: f64, target_count: usize) -> (Vec<f64>, f64, u32) {
    if !lo.is_finite() || !hi.is_finite() {
        return (vec![0.0, 1.0], 1.0, 5);
    }
    if is_flat(lo, hi) {
        return (vec![lo], 1.0, 5);
    }
    let (a, b) = if lo < hi { (lo, hi) } else { (hi, lo) };
    let (step, sub_divs) = nice_step(b - a, target_count);
    if !step.is_finite() || step <= 0.0 {
        return (vec![a, b], 1.0, 5);
    }
    let start = (a / step).floor() * step;
    let mut ticks = Vec::new();
    let mut cur = start;
    let mut guard = 0usize;
    while cur <= b + step * 0.5001 && guard < 64 {
        let cleaned = if cur.abs() < step * 1e-9 { 0.0 } else { cur };
        ticks.push(cleaned);
        cur += step;
        guard += 1;
    }
    if ticks.is_empty() {
        ticks.push(a);
        ticks.push(b);
    }
    (ticks, step, sub_divs)
}

pub(super) fn format_number(val: f64) -> String {
    format_tick(val, 1.0)
}

/// Format a tick against its axis span, so a femto-scale axis keeps its labels
/// while rounding noise around zero still prints as zero.
pub(super) fn format_tick(val: f64, span: f64) -> String {
    if !val.is_finite() {
        return "—".into();
    }
    let abs_v = val.abs();
    if abs_v == 0.0 || abs_v < 1e-13 * tolerance_scale(span) {
        return "0".into();
    }
    if abs_v >= 1_000_000.0 || abs_v < 1e-3 {
        let raw = format!("{val:.2e}");
        return raw
            .replace("e+0", "e")
            .replace("e+", "e")
            .replace("e-0", "e-");
    }
    if (val - val.round()).abs() < 1e-9 && abs_v < 1_000_000.0 {
        return format!("{}", val.round() as i64);
    }
    let formatted = if abs_v >= 100.0 {
        format!("{val:.1}")
    } else if abs_v >= 1.0 {
        format!("{val:.2}")
    } else {
        format!("{val:.3}")
    };
    formatted
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}

pub(super) fn superscript_int(exp: i32) -> String {
    let text = exp.to_string();
    text.chars()
        .map(|ch| match ch {
            '-' => '⁻',
            '0' => '⁰',
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '4' => '⁴',
            '5' => '⁵',
            '6' => '⁶',
            '7' => '⁷',
            '8' => '⁸',
            '9' => '⁹',
            other => other,
        })
        .collect()
}

pub(super) fn format_log_decade(exp: i32, coeff: u32, use_superscript: bool) -> String {
    if use_superscript {
        if coeff == 1 {
            format!("10{}", superscript_int(exp))
        } else {
            format!("{coeff}×10{}", superscript_int(exp))
        }
    } else {
        let value = (coeff as f64) * 10_f64.powi(exp);
        format_tick(value, value)
    }
}

pub(super) fn build_log_ticks(
    d_min: f64,
    d_max: f64,
    reverse: bool,
    use_superscript: bool,
) -> (Vec<Value>, Vec<f64>) {
    let span = (d_max - d_min).max(1e-9);
    let lo_exp = d_min.floor() as i32;
    let hi_exp = d_max.ceil() as i32;
    let mut major = Vec::new();
    let mut minor = Vec::new();

    let norm_of = |t: f64| -> f64 {
        let u = (t - d_min) / span;
        if reverse {
            1.0 - u
        } else {
            u
        }
    };

    let decade_step = if (hi_exp - lo_exp) > 12 {
        (((hi_exp - lo_exp) as f64) / 8.0).ceil() as i32
    } else {
        1
    };

    for exp in lo_exp..=hi_exp {
        if decade_step == 1 || (exp - lo_exp) % decade_step == 0 {
            let pos = exp as f64;
            if pos >= d_min - 1e-7 && pos <= d_max + 1e-7 {
                let n = norm_of(pos).clamp(0.0, 1.0);
                major.push(json!({
                    "value": 10_f64.powi(exp),
                    "coord": pos,
                    "norm": n,
                    "label": format_log_decade(exp, 1, use_superscript),
                }));
            }
        }
        if (hi_exp - lo_exp) <= 14 {
            for mult in 2..=9u32 {
                let pos = exp as f64 + (mult as f64).log10();
                if pos > d_min + 1e-7 && pos < d_max - 1e-7 {
                    minor.push(norm_of(pos));
                }
            }
        }
    }

    // When zoomed into fewer than 2 integer decades, enrich major labels with 2 & 5 multiples.
    if major.len() < 2 && (hi_exp - lo_exp) <= 3 {
        major.clear();
        for exp in (lo_exp - 1)..=hi_exp {
            for mult in [1u32, 2, 5] {
                let pos = exp as f64 + (mult as f64).log10();
                if pos >= d_min - 1e-7 && pos <= d_max + 1e-7 {
                    let n = norm_of(pos).clamp(0.0, 1.0);
                    let val = (mult as f64) * 10_f64.powi(exp);
                    let label = if mult == 1 {
                        format_log_decade(exp, 1, use_superscript)
                    } else if (-2..=4).contains(&exp) {
                        format_tick(val, val)
                    } else {
                        format_log_decade(exp, mult, use_superscript)
                    };
                    major.push(json!({
                        "value": val,
                        "coord": pos,
                        "norm": n,
                        "label": label,
                    }));
                }
            }
        }
    }

    (major, minor)
}

pub(super) fn build_linear_ticks(
    lo: f64,
    hi: f64,
    target_count: usize,
    reverse: bool,
    include_minor: bool,
) -> (Vec<Value>, Vec<f64>) {
    let span = positive_span(hi - lo, 1e-12);
    let (raw_ticks, step, sub_divs) = nice_ticks_with_step(lo, hi, target_count);
    let norm_of = |v: f64| -> f64 {
        let u = (v - lo) / span;
        if reverse {
            1.0 - u
        } else {
            u
        }
    };

    let mut major = Vec::new();
    for &t in &raw_ticks {
        if t >= lo - span * 1e-5 && t <= hi + span * 1e-5 {
            major.push(json!({
                "value": t,
                "coord": t,
                "norm": norm_of(t).clamp(0.0, 1.0),
                "label": format_tick(t, span),
            }));
        }
    }
    if major.is_empty() {
        for (t, n) in [
            (lo, if reverse { 1.0 } else { 0.0 }),
            (hi, if reverse { 0.0 } else { 1.0 }),
        ] {
            major.push(json!({
                "value": t,
                "coord": t,
                "norm": n,
                "label": format_tick(t, span),
            }));
        }
    }

    let mut minor = Vec::new();
    if include_minor && step.is_finite() && step > 0.0 && sub_divs >= 2 {
        let first_base = (lo / step).floor() * step;
        let count = (((hi - first_base) / step).ceil() as usize).min(64);
        for i in 0..=count {
            let base = first_base + (i as f64) * step;
            for sub in 1..sub_divs {
                let pos = base + step * (sub as f64) / (sub_divs as f64);
                if pos > lo + span * 1e-5 && pos < hi - span * 1e-5 {
                    minor.push(norm_of(pos));
                }
            }
        }
    }

    (major, minor)
}

pub(crate) fn fixed_axis_ticks(
    lo: f64,
    hi: f64,
    step: f64,
    subdivisions: usize,
) -> (Vec<f64>, Vec<f64>) {
    let mut major = Vec::new();
    let mut minor = Vec::new();
    if !lo.is_finite() || !hi.is_finite() || !step.is_finite() || hi <= lo || step <= 0. {
        return (major, minor);
    }
    let first = (lo / step).floor();
    let count = ((hi - lo) / step).ceil() as usize;
    if count > 1000 {
        return (major, minor);
    }
    let subdivisions = subdivisions.min(50);
    for index in 0..=count + 1 {
        let value = (first + index as f64) * step;
        if value >= lo && value <= hi {
            major.push(value);
        }
        for sub in 1..=subdivisions {
            let value = value + step * sub as f64 / (subdivisions + 1) as f64;
            if value > lo && value < hi {
                minor.push(value);
            }
        }
    }
    (major, minor)
}

/// Workbook Cartesian ticks preserve the older clipped range and spacing rules.
/// The advanced axis plan uses a different rounding policy for its own ticks.
pub(super) fn cartesian_automatic_ticks(mut lo: f64, mut hi: f64, target_count: usize) -> Vec<f64> {
    if !lo.is_finite() || !hi.is_finite() {
        return vec![0., 1.];
    }
    if hi <= lo || is_flat(lo, hi) {
        let delta = 1.0_f64.max(lo.abs() * 0.1);
        lo -= delta;
        hi += delta;
    }
    let raw_step = (hi - lo) / target_count.max(2) as f64;
    let magnitude = 10.0_f64.powf(raw_step.log10().floor());
    let normalized = raw_step / magnitude;
    let step = magnitude
        * match normalized {
            n if n <= 1.5 => 1.,
            n if n <= 3. => 2.,
            n if n <= 7. => 5.,
            _ => 10.,
        };
    if !step.is_finite() || step <= 0. {
        return vec![lo, hi];
    }
    let mut value = ((lo - (step * 1e-9).min(1e-12)) / step).ceil() * step;
    let mut ticks = Vec::new();
    while value <= hi + step * 1e-6 && ticks.len() < 64 {
        ticks.push(if value.abs() < step * 1e-9 { 0. } else { value });
        value += step;
    }
    if ticks.is_empty() {
        vec![lo, hi]
    } else {
        ticks
    }
}

pub fn cartesian_linear_ticks(
    lo: f64,
    hi: f64,
    target_count: usize,
    step: f64,
    subdivisions: usize,
) -> (Vec<f64>, Vec<f64>) {
    let major = if step > 0. {
        fixed_axis_ticks(lo, hi, step, 0).0
    } else {
        cartesian_automatic_ticks(lo, hi, target_count)
    };
    let minor = if subdivisions == 0 {
        Vec::new()
    } else {
        let step = match major.as_slice() {
            [first, second, ..] => second - first,
            _ => hi - lo,
        };
        fixed_axis_ticks(lo, hi, step, subdivisions).1
    };
    (major, minor)
}

/// Return transformed tick coordinates in the same order as the painter.
pub fn cartesian_log_ticks(lo: f64, hi: f64, grid: bool) -> Option<Vec<(f64, bool)>> {
    if hi < lo {
        return Some(Vec::new());
    }
    let start = lo.floor();
    let end = hi.ceil();
    // Also cover padding just outside the logarithms of finite f64 data.
    if !start.is_finite() || !end.is_finite() || start < -1024. || end > 1024. {
        return None;
    }
    let (start, end) = (start as i32, end as i32);
    let minor = grid && end - start <= 8;
    let mut ticks = Vec::new();
    for exponent in start..=end {
        let coordinate = f64::from(exponent);
        if coordinate >= lo && coordinate <= hi {
            ticks.push((coordinate, true));
        }
        if minor {
            for multiplier in [2.0_f64, 5.] {
                let coordinate = coordinate + multiplier.log10();
                if coordinate > lo && coordinate < hi {
                    ticks.push((coordinate, false));
                }
            }
        }
    }
    Some(ticks)
}

pub fn cartesian_category_ticks(lo: f64, hi: f64, count: usize, slots: usize) -> Vec<usize> {
    let step = count.div_ceil(slots.max(2)).max(1);
    (0..count)
        .step_by(step)
        .filter(|&index| lo - 0.5 <= index as f64 && index as f64 <= hi + 0.5)
        .collect()
}
