#![allow(clippy::manual_range_contains)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs:1-101
// Source file SHA-256: fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6
//! Advanced scientific axis & scale planning for CarbonPlot:
//! - Broken linear Y axis (`none`, `auto` outlier-gap detection, `manual` `[start, end]`)
//! - Dual Y axis (`Y1` left + `Y2` right with independent linear/log domain & ticks)
//! - Secondary Top X axis (`K <-> °C`, `Arrhenius 1000/T`, `1/X`, `linear a*X + b`)
//! - Logarithmic X / Y / Y2 with `2..9` decade minor ticks & `10^n` superscripts
//! - Reversed X and Y coordinate orientations

use serde_json::{json, Value};
use std::collections::HashSet;

const MIN_TOP_TICK_SPACING_NORM: f64 = 0.075;

#[derive(Default)]
pub struct LinearAxisExtrema {
    pub x: Option<[f64; 2]>,
    pub y: Option<[f64; 2]>,
}

impl LinearAxisExtrema {
    pub fn add_point(&mut self, x: Option<f64>, y: f64, errors: [Option<f64>; 2]) {
        if !y.is_finite() {
            return;
        }
        self.add_x(x);
        extend_range(&mut self.y, y);
        for value in errors.into_iter().flatten() {
            extend_range(&mut self.y, value);
        }
    }

    pub fn add_x(&mut self, x: Option<f64>) {
        if let Some(x) = x {
            extend_range(&mut self.x, x);
        }
    }
}

fn extend_range(range: &mut Option<[f64; 2]>, value: f64) {
    if value.is_finite() {
        let [low, high] = range.get_or_insert([value, value]);
        // Keep the first observation on ties, including signed zero.
        if value < *low {
            *low = value;
        }
        if value > *high {
            *high = value;
        }
    }
}

pub struct ReplicateErrorPolicy {
    pub bars_visible: bool,
    pub uses_saved_direction: bool,
    pub horizontal_extent: bool,
    pub vertical_extent: bool,
}

pub fn replicate_error_policy(
    mode: &str,
    chart: &str,
    display: &str,
    saved_bars: Option<bool>,
    saved_direction: Option<&str>,
) -> ReplicateErrorPolicy {
    let uses_saved_direction = mode.ends_with("_xy")
        && matches!(chart, "line_markers" | "smooth_markers" | "line" | "scatter");
    let direction = if uses_saved_direction { saved_direction } else { None };
    let bars_visible = saved_bars.unwrap_or(matches!(display, "both" | "bars"));
    ReplicateErrorPolicy {
        bars_visible,
        uses_saved_direction,
        horizontal_extent: bars_visible && direction != Some("y"),
        // A confidence band still contributes its vertical range with X-only bars.
        vertical_extent: direction != Some("x") || matches!(display, "both" | "band"),
    }
}

/// The left Y zero owns a shared bottom-left origin. Keep separate zeros
/// when panning/reversal places them on different parts of the frame.
pub fn shared_origin_labels(x: [f64; 4], y: [f64; 4]) -> bool {
    if !x.iter().chain(y.iter()).all(|v| v.is_finite()) {
        return false;
    }
    let gap = x[0] + x[2] / 2. - (y[0] + y[2]);
    let vertical_gap = x[1] - (y[1] + y[3] / 2.);
    (0. ..=20.).contains(&gap) && vertical_gap.abs() <= x[3].max(y[3])
}

pub fn main_tick_label(value: f64, power: i32, digits: usize) -> String {
    let scaled = value / 10_f64.powi(power.clamp(-300, 300));
    if !scaled.is_finite() {
        return String::new();
    }
    if scaled == 0. {
        return "0".into();
    }
    // A nonzero coordinate must never become another origin label. This also
    // applies after a user-selected axis multiplier scales ordinary values down.
    if scaled.abs() < 1e-6 {
        return format!("{scaled:.3e}");
    }
    let rounded = scaled.round_ties_even();
    if rounded != 0. && (scaled - rounded).abs() <= (scaled.abs() * 1e-9).max(1e-9) {
        return if rounded == 0. {
            "0".into()
        } else {
            format!("{rounded:.0}")
        };
    }
    let digits = if digits == 0 { 2 } else { digits.clamp(1, 8) };
    let exponent = scaled.abs().log10().floor() as i32;
    let decimals = if scaled.abs() >= 1. {
        digits as i32 - exponent - 1
    } else {
        digits as i32 + exponent.abs()
    }
    .clamp(0, 8) as usize;
    let text = format!("{scaled:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

pub(crate) fn automatic_scientific_power(low: f64, high: f64) -> i64 {
    let magnitude = low.abs().max(high.abs());
    if magnitude == 0.0 {
        return 0;
    }
    let exponent = magnitude.log10().floor() as i64;
    if (-2..=2).contains(&exponent) {
        0
    } else {
        exponent.clamp(-12, 12)
    }
}

pub(crate) fn pin_axis_origin(bounds: &mut [f64]) {
    bounds[0] = 0.;
    if bounds[1] <= 0. {
        bounds[1] = 1.;
    }
}

/// Main application Grid X/Y values are target counts, not physical spacing.
/// Keep its balanced density and 1/2/2.5/5 spacing semantics independent of
/// the standalone Carbon workspace's explicit-step controls.
pub fn main_grid_ticks(
    config: &Value,
    axis: &str,
    minimum: f64,
    maximum: f64,
    width: f64,
    height: f64,
) -> (Vec<f64>, Vec<f64>) {
    if !matches!(axis, "x" | "y")
        || !minimum.is_finite()
        || !maximum.is_finite()
        || maximum <= minimum
        || !(maximum - minimum).is_finite()
    {
        return (Vec::new(), Vec::new());
    }
    let size = |v: f64| if v.is_finite() && v > 0. { v } else { 1. };
    let (width, height) = (size(width), size(height));
    let bounded = |v: f64| v.clamp(1., 250.);
    let positive = |key: &str| {
        config[key]
            .as_f64()
            .filter(|v| v.is_finite() && *v > 0.)
            .map(bounded)
    };
    let (x, y) = match (positive("x_tick"), positive("y_tick")) {
        (Some(x), Some(y)) => (x, y),
        (Some(x), None) => (x, bounded(x * height / width)),
        (None, Some(y)) => (bounded(y * width / height), y),
        _ => (bounded(width / 100.), bounded(height / 100.)),
    };
    let proportional = config["grid_proportional"] == true;
    let target = if proportional {
        config[format!("{axis}_grid_divisions")]
            .as_f64()
            .unwrap_or(5.)
            .clamp(1., 250.)
            .round()
    } else if axis == "x" {
        x
    } else {
        y
    };
    let raw = (maximum - minimum) / target;
    let step = if proportional {
        raw
    } else {
        let base = 10_f64.powf(raw.log10().floor());
        let fraction = raw / base;
        let mut best: f64 = 1.;
        for nice in [2., 2.5, 5., 10.] {
            if (fraction - nice).abs() < (fraction - best).abs() {
                best = nice;
            }
        }
        best * base
    };
    if !step.is_finite() || step <= 0. {
        return (Vec::new(), Vec::new());
    }
    let first = if proportional {
        minimum
    } else {
        (minimum / step).floor() * step
    };
    let count = ((maximum - first) / step).ceil().min(1000.) as usize;
    let divisions = |key: &str| config[key].as_u64().unwrap_or(0).min(50) as usize;
    let (sx, sy) = (
        divisions("x_grid_subdivisions"),
        divisions("y_grid_subdivisions"),
    );
    let subdivisions = match (sx, sy) {
        (0, 0) => 1,
        (x, 0) => x,
        (0, y) => y,
        (x, y) => {
            if axis == "x" {
                x
            } else {
                y
            }
        }
    };
    let mut major = Vec::new();
    let mut minor = Vec::new();
    let tolerance = step * 1e-10;
    for i in 0..=count {
        let value = if proportional && i == target as usize {
            maximum
        } else {
            first + i as f64 * step
        };
        if value >= minimum - tolerance && value <= maximum + tolerance {
            let value = value.clamp(minimum, maximum);
            if major.last().is_none_or(|previous| *previous != value) {
                major.push(value);
            }
        }
        for sub in 1..=subdivisions {
            let value = value + step * sub as f64 / (subdivisions + 1) as f64;
            if value > minimum && value < maximum {
                minor.push(value);
            }
        }
    }
    (major, minor)
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs:102-663
// Source file SHA-256: fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6
#[derive(Clone, Debug)]
struct PointSample {
    x: Option<f64>,
    y: f64,
    col_index: usize,
    err_low: Option<f64>,
    err_high: Option<f64>,
    x_error: [Option<f64>; 2],
}

#[derive(Clone, Debug)]
struct SeriesSample {
    name: String,
    points: Vec<PointSample>,
}

#[derive(Clone, Copy, Debug)]
pub struct YBreakPlan {
    pub start: f64,
    pub end: f64,
    pub lower_fraction: f64,
    pub gap_fraction: f64,
}

impl YBreakPlan {
    pub fn upper_fraction(self) -> f64 {
        (1.0 - self.lower_fraction - self.gap_fraction).max(0.05)
    }

    pub fn map_norm(self, y: f64, y_min: f64, y_max: f64) -> f64 {
        let lower_span = (self.start - y_min).max(1e-12);
        let break_span = (self.end - self.start).max(1e-12);
        let upper_span = (y_max - self.end).max(1e-12);
        let upper_frac = self.upper_fraction();
        if y <= self.start {
            self.lower_fraction * ((y - y_min) / lower_span)
        } else if y >= self.end {
            self.lower_fraction + self.gap_fraction + upper_frac * ((y - self.end) / upper_span)
        } else {
            self.lower_fraction + self.gap_fraction * ((y - self.start) / break_span)
        }
    }
}

fn nice_step(span: f64, target_count: usize) -> (f64, u32) {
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
    if (hi - lo).abs() < 1e-12 {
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

fn format_number(val: f64) -> String {
    if !val.is_finite() {
        return "—".into();
    }
    let abs_v = val.abs();
    if abs_v == 0.0 || abs_v < 1e-13 {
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

fn superscript_int(exp: i32) -> String {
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

fn format_log_decade(exp: i32, coeff: u32, use_superscript: bool) -> String {
    if use_superscript {
        if coeff == 1 {
            format!("10{}", superscript_int(exp))
        } else {
            format!("{coeff}×10{}", superscript_int(exp))
        }
    } else {
        let value = (coeff as f64) * 10_f64.powi(exp);
        format_number(value)
    }
}

fn build_log_ticks(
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
                        format_number(val)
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

fn build_linear_ticks(
    lo: f64,
    hi: f64,
    target_count: usize,
    reverse: bool,
    include_minor: bool,
) -> (Vec<Value>, Vec<f64>) {
    let span = (hi - lo).max(1e-12);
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
                "label": format_number(t),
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
                "label": format_number(t),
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
fn cartesian_automatic_ticks(mut lo: f64, mut hi: f64, target_count: usize) -> Vec<f64> {
    if !lo.is_finite() || !hi.is_finite() {
        return vec![0., 1.];
    }
    if hi <= lo + 1e-12 {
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
    let mut value = ((lo - 1e-12) / step).ceil() * step;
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

fn build_workbook_linear_ticks(
    [lo, hi]: [f64; 2],
    reverse: bool,
    include_minor: bool,
    settings: &Value,
    axis: &str,
) -> (Vec<Value>, Vec<f64>) {
    let Some(step) = settings[axis]["step"].as_f64().filter(|step| *step > 0.) else {
        return build_linear_ticks(lo, hi, 6, reverse, include_minor);
    };
    let subdivisions = settings[axis]["subdivisions"].as_u64().unwrap_or_default() as usize;
    let (major, minor) = fixed_axis_ticks(lo, hi, step, subdivisions);
    let norm = |value| {
        let position = (value - lo) / (hi - lo);
        if reverse {
            1. - position
        } else {
            position
        }
    };
    (major.into_iter().map(|value| json!({
        "value": value, "coord": value, "norm": norm(value), "label": format_number(value),
    })).collect(), minor.into_iter().map(norm).collect())
}

fn compute_y_domain(
    values: &[f64],
    chart_type: &str,
    use_log: bool,
    tight: bool,
) -> ([f64; 2], usize) {
    if use_log {
        let mut omitted = 0usize;
        let mut pos = Vec::new();
        for &v in values {
            if v.is_finite() {
                if v > 0.0 {
                    pos.push(v);
                } else {
                    omitted += 1;
                }
            }
        }
        if pos.is_empty() {
            return ([0.0, 3.0], omitted);
        }
        let min_v = pos.iter().copied().fold(f64::INFINITY, f64::min);
        let max_v = pos.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if tight && max_v > min_v {
            return ([min_v.log10(), max_v.log10()], omitted);
        }
        let mut y_min = min_v.log10().floor();
        let mut y_max = max_v.log10().ceil();
        if (y_max - y_min) < 1.0 {
            y_min -= 0.5;
            y_max += 0.5;
        } else {
            y_min -= 0.12;
            y_max += 0.18;
        }
        return ([y_min, y_max], omitted);
    }

    let finite: Vec<f64> = values.iter().copied().filter(|v| v.is_finite()).collect();
    if finite.is_empty() {
        return ([0.0, 1.0], 0);
    }
    let raw_min = finite.iter().copied().fold(f64::INFINITY, f64::min);
    let raw_max = finite.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut y_min = if (raw_min >= 0.0 && (!tight || raw_min <= raw_max * 0.12))
        || matches!(chart_type, "grouped_bar" | "stacked_bar" | "area")
    {
        0.0_f64.min(raw_min)
    } else {
        raw_min
    };
    let mut y_max = if tight && matches!(chart_type, "grouped_bar" | "stacked_bar" | "area") {
        raw_max.max(0.0)
    } else {
        raw_max
    };
    if (y_max - y_min).abs() < 1e-12 {
        let delta = y_max.abs().max(1.0) * 0.2;
        if y_min == 0.0 {
            y_max = delta;
        } else {
            y_min -= delta;
            y_max += delta;
        }
    } else if !tight {
        let span = y_max - y_min;
        y_max += span * 0.08;
        if y_min < 0.0 {
            y_min -= span * 0.06;
        }
    }
    ([y_min, y_max], 0)
}

fn round_up_clean(val: f64, ref_span: f64) -> f64 {
    let (step, _) = nice_step(ref_span.max(1e-9), 6);
    let half = (step * 0.5).max(1e-12);
    (val / half).ceil() * half
}

fn round_down_clean(val: f64, ref_span: f64) -> f64 {
    let (step, _) = nice_step(ref_span.max(1e-9), 6);
    let half = (step * 0.5).max(1e-12);
    (val / half).floor() * half
}

fn detect_auto_y_break(values: &[f64], y_min: f64, y_max: f64) -> Option<(YBreakPlan, [f64; 2])> {
    let mut inside: Vec<f64> = values
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v >= y_min && *v <= y_max)
        .collect();
    if inside.len() < 3 {
        return None;
    }
    inside.sort_by(f64::total_cmp);
    let total_span = y_max - y_min;
    if !total_span.is_finite() || total_span <= 0.0 {
        return None;
    }

    // Find the largest interior gap across sorted data points.
    let mut best_idx = None;
    let mut best_gap = 0.0_f64;
    for i in 0..(inside.len() - 1) {
        let low_val = inside[i];
        let high_val = inside[i + 1];
        let gap = high_val - low_val;
        // Require a meaningful lower cluster above y_min so [0, 0, 0, 100] doesn't break at 0.
        if low_val <= y_min + total_span * 0.015 {
            continue;
        }
        if gap > best_gap {
            best_gap = gap;
            best_idx = Some(i);
        }
    }

    let split = best_idx?;
    if best_gap < total_span * 0.38 {
        return None;
    }

    let low_max = inside[split];
    let high_min = inside[split + 1];
    let high_max = *inside.last().unwrap();
    let lower_span = (low_max - y_min).max(1e-9);
    let upper_data_span = (high_max - high_min)
        .max(high_max.abs() * 0.06)
        .max(lower_span * 0.25);

    let desired_start = low_max + (lower_span * 0.14).min(best_gap * 0.22);
    let mut break_start = round_up_clean(desired_start, lower_span);
    if break_start <= low_max || break_start >= low_max + best_gap * 0.45 {
        break_start = low_max + (lower_span * 0.12).min(best_gap * 0.25);
    }

    let desired_end = high_min - (upper_data_span * 0.35).min(best_gap * 0.25);
    let mut break_end = round_down_clean(desired_end, upper_data_span);
    if break_end >= high_min || break_end <= break_start + best_gap * 0.15 {
        break_end = high_min - (best_gap * 0.12).min(upper_data_span * 0.30);
    }

    if !(y_min < break_start && break_start < break_end && break_end < high_max) {
        return None;
    }

    // Refine y_max so the upper band has comfortable headroom proportional to the upper segment,
    // rather than 8% of the un-broken span (which can look excessive above a narrow upper band).
    let refined_upper_span = (high_max - break_end).max(1e-9);
    let refined_y_max = round_up_clean(high_max + refined_upper_span * 0.22, refined_upper_span)
        .max(high_max + refined_upper_span * 0.12);

    let lower_count = split + 1;
    let total_count = inside.len();
    let point_share = (lower_count as f64) / (total_count as f64);
    let gap_fraction = 0.065;
    let raw_lower_share = (0.5 * 0.52 + 0.5 * point_share).clamp(0.32, 0.70);
    let lower_fraction = (1.0 - gap_fraction) * raw_lower_share;

    Some((
        YBreakPlan {
            start: break_start,
            end: break_end,
            lower_fraction,
            gap_fraction,
        },
        [y_min, refined_y_max],
    ))
}

fn build_broken_y_ticks(
    y_min: f64,
    y_max: f64,
    plan: YBreakPlan,
    reverse: bool,
    include_minor: bool,
) -> (Vec<Value>, Vec<f64>) {
    let norm_of = |v: f64| -> f64 {
        let u = plan.map_norm(v, y_min, y_max);
        if reverse {
            1.0 - u
        } else {
            u
        }
    };

    let lower_target = if plan.lower_fraction >= 0.50 { 5 } else { 4 };
    let upper_target = if plan.upper_fraction() >= 0.40 { 4 } else { 3 };

    let (low_raw, low_step, low_sub) = nice_ticks_with_step(y_min, plan.start, lower_target);
    let (high_raw, high_step, high_sub) = nice_ticks_with_step(plan.end, y_max, upper_target);

    let mut major = Vec::new();
    let lower_span = (plan.start - y_min).max(1e-12);
    for &t in &low_raw {
        // Keep ticks inside [y_min, break_start], leaving a tiny clearance before the slash mark.
        if t >= y_min - lower_span * 1e-4 && t <= plan.start - lower_span * 0.03 {
            major.push(json!({
                "value": t,
                "coord": t,
                "norm": norm_of(t).clamp(0.0, 1.0),
                "segment": "lower",
                "label": format_number(t),
            }));
        }
    }
    if major.is_empty() {
        major.push(json!({
            "value": y_min,
            "coord": y_min,
            "norm": norm_of(y_min).clamp(0.0, 1.0),
            "segment": "lower",
            "label": format_number(y_min),
        }));
    }

    let upper_span = (y_max - plan.end).max(1e-12);
    let mut upper_added = 0usize;
    for &t in &high_raw {
        if t >= plan.end + upper_span * 0.04 && t <= y_max + upper_span * 1e-4 {
            major.push(json!({
                "value": t,
                "coord": t,
                "norm": norm_of(t).clamp(0.0, 1.0),
                "segment": "upper",
                "label": format_number(t),
            }));
            upper_added += 1;
        }
    }
    if upper_added == 0 {
        let mid = 0.5 * (plan.end + y_max);
        major.push(json!({
            "value": mid,
            "coord": mid,
            "norm": norm_of(mid).clamp(0.0, 1.0),
            "segment": "upper",
            "label": format_number(mid),
        }));
    }

    let mut minor = Vec::new();
    if include_minor {
        if low_step > 0.0 && low_sub >= 2 {
            let first = (y_min / low_step).floor() * low_step;
            let count = (((plan.start - first) / low_step).ceil() as usize).min(48);
            for i in 0..=count {
                let base = first + (i as f64) * low_step;
                for sub in 1..low_sub {
                    let pos = base + low_step * (sub as f64) / (low_sub as f64);
                    if pos > y_min + lower_span * 1e-4 && pos < plan.start - lower_span * 0.02 {
                        minor.push(norm_of(pos));
                    }
                }
            }
        }
        if high_step > 0.0 && high_sub >= 2 {
            let first = (plan.end / high_step).floor() * high_step;
            let count = (((y_max - first) / high_step).ceil() as usize).min(48);
            for i in 0..=count {
                let base = first + (i as f64) * high_step;
                for sub in 1..high_sub {
                    let pos = base + high_step * (sub as f64) / (high_sub as f64);
                    if pos > plan.end + upper_span * 0.02 && pos < y_max - upper_span * 1e-4 {
                        minor.push(norm_of(pos));
                    }
                }
            }
        }
    }

    (major, minor)
}

#[allow(clippy::too_many_arguments)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs:664-927
// Source file SHA-256: fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6
fn build_top_x_axis(
    units: &dyn crate::units::UnitResolver,
    mode: &str,
    scale: f64,
    offset: f64,
    custom_title: &str,
    x_unit: &str,
    lang: &str,
    x_domain: [f64; 2],
    use_log_x: bool,
    reverse_x: bool,
    include_minor: bool,
) -> Value {
    if mode == "none" {
        return json!({
            "active": false,
            "mode": "none",
            "label": "",
            "ticks": [],
            "minor_ticks": [],
        });
    }

    // Physical primary X range visible in the plot window.
    let raw_x0 = if use_log_x {
        10_f64.powf(x_domain[0])
    } else {
        x_domain[0]
    };
    let raw_x1 = if use_log_x {
        10_f64.powf(x_domain[1])
    } else {
        x_domain[1]
    };
    let (phys_lo, phys_hi) = if raw_x0 <= raw_x1 {
        (raw_x0, raw_x1)
    } else {
        (raw_x1, raw_x0)
    };
    let domain_span = (x_domain[1] - x_domain[0]).max(1e-12);

    let norm_from_phys_x = |x_val: f64| -> Option<f64> {
        if !x_val.is_finite() {
            return None;
        }
        let coord = if use_log_x {
            if x_val <= 0.0 {
                return None;
            }
            x_val.log10()
        } else {
            x_val
        };
        if coord < x_domain[0] - domain_span * 1e-5 || coord > x_domain[1] + domain_span * 1e-5 {
            return None;
        }
        let u = ((coord - x_domain[0]) / domain_span).clamp(0.0, 1.0);
        Some(if reverse_x { 1.0 - u } else { u })
    };

    let mut candidate_ticks: Vec<(f64, f64, String)> = Vec::new();
    let mut minor_norms: Vec<f64> = Vec::new();
    let default_label: String;

    // Temperature modes resolve the X unit through the shared unit catalog.
    let (temp_slope, temp_offset) = if matches!(mode, "celsius_kelvin" | "arrhenius") {
        match units
            .temperature_affine(x_unit)
            .map(|a| (a.scale(), a.offset()))
        {
            Ok(affine) => affine,
            Err(message) => {
                return json!({
                    "active": false,
                    "mode": mode,
                    "label": "",
                    "ticks": [],
                    "minor_ticks": [],
                    "unit_error": message.to_string(),
                });
            }
        }
    } else {
        (1.0, 0.0)
    };

    match mode {
        "celsius_kelvin" => {
            let from_c = (temp_slope - 1.0).abs() > 1e-12 || temp_offset != 0.0;
            // Non-Kelvin axes show Kelvin (K = slope * x + offset); Kelvin axes show Celsius.
            let (aff_a, aff_b) = if from_c {
                (temp_slope, temp_offset)
            } else {
                let (_, celsius_offset) = units
                    .temperature_affine("°C")
                    .map(|a| (a.scale(), a.offset()))
                    .unwrap_or((1.0, 0.0));
                (1.0, -celsius_offset)
            };
            default_label = if from_c {
                if lang == "EN" {
                    "Temperature (K)".into()
                } else {
                    "Sıcaklık (K)".into()
                }
            } else if lang == "EN" {
                "Temperature (°C)".into()
            } else {
                "Sıcaklık (°C)".into()
            };
            let u_lo = aff_a * phys_lo + aff_b;
            let u_hi = aff_a * phys_hi + aff_b;
            let (ticks, step, sub_divs) = nice_ticks_with_step(u_lo, u_hi, 6);
            for u_val in ticks {
                let x_val = (u_val - aff_b) / aff_a;
                if let Some(norm) = norm_from_phys_x(x_val) {
                    candidate_ticks.push((norm, u_val, format_number(u_val)));
                }
            }
            if include_minor && step > 0.0 && sub_divs >= 2 {
                let first = (u_lo.min(u_hi) / step).floor() * step;
                let count = (((u_lo.max(u_hi) - first) / step).ceil() as usize).min(48);
                for i in 0..=count {
                    let base = first + (i as f64) * step;
                    for sub in 1..sub_divs {
                        let u_val = base + step * (sub as f64) / (sub_divs as f64);
                        if let Some(norm) = norm_from_phys_x((u_val - aff_b) / aff_a) {
                            if norm > 0.002 && norm < 0.998 {
                                minor_norms.push(norm);
                            }
                        }
                    }
                }
            }
        }
        "arrhenius" => {
            default_label = "1000 / T (K⁻¹)".into();
            let k_lo = (temp_slope * phys_lo + temp_offset).max(1.0);
            let k_hi = temp_slope * phys_hi + temp_offset;
            if k_hi > k_lo + 1e-6 {
                let u_min = 1000.0 / k_hi;
                let u_max = 1000.0 / k_lo;
                let (ticks, _, _) = nice_ticks_with_step(u_min, u_max, 6);
                for u_val in ticks {
                    if u_val > 1e-9 {
                        let x_val = ((1000.0 / u_val) - temp_offset) / temp_slope;
                        if let Some(norm) = norm_from_phys_x(x_val) {
                            candidate_ticks.push((norm, u_val, format_number(u_val)));
                        }
                    }
                }
            }
        }
        "reciprocal" => {
            default_label = "1 / X".into();
            // Choose the wider positive or negative sub-interval that avoids zero.
            let pos_span = if phys_hi > 0.0 {
                phys_hi - phys_lo.max(1e-9)
            } else {
                0.0
            };
            let neg_span = if phys_lo < 0.0 {
                phys_hi.min(-1e-9) - phys_lo
            } else {
                0.0
            };
            let interval = if pos_span >= neg_span && pos_span > 0.0 {
                let a = phys_lo.max((phys_hi * 0.02).max(1e-9));
                (a < phys_hi).then_some((a, phys_hi))
            } else if neg_span > 0.0 {
                let b = phys_hi.min((phys_lo * 0.02).min(-1e-9));
                (phys_lo < b).then_some((phys_lo, b))
            } else {
                None
            };
            if let Some((a, b)) = interval {
                let u0 = 1.0 / b;
                let u1 = 1.0 / a;
                let (ticks, _, _) = nice_ticks_with_step(u0.min(u1), u0.max(u1), 6);
                for u_val in ticks {
                    if u_val.abs() > 1e-12 {
                        let x_val = 1.0 / u_val;
                        if let Some(norm) = norm_from_phys_x(x_val) {
                            candidate_ticks.push((norm, u_val, format_number(u_val)));
                        }
                    }
                }
            }
        }
        "linear" => {
            let a = if scale.is_finite() && scale.abs() > 1e-12 {
                scale
            } else {
                1.0
            };
            let b = if offset.is_finite() { offset } else { 0.0 };
            default_label = if b.abs() < 1e-12 {
                format!("{}·X", format_number(a))
            } else if b > 0.0 {
                format!("{}·X + {}", format_number(a), format_number(b))
            } else {
                format!("{}·X - {}", format_number(a), format_number(b.abs()))
            };
            let u0 = a * phys_lo + b;
            let u1 = a * phys_hi + b;
            let (ticks, step, sub_divs) = nice_ticks_with_step(u0.min(u1), u0.max(u1), 6);
            for u_val in ticks {
                let x_val = (u_val - b) / a;
                if let Some(norm) = norm_from_phys_x(x_val) {
                    candidate_ticks.push((norm, u_val, format_number(u_val)));
                }
            }
            if include_minor && step > 0.0 && sub_divs >= 2 {
                let first = (u0.min(u1) / step).floor() * step;
                let count = (((u0.max(u1) - first) / step).ceil() as usize).min(48);
                for i in 0..=count {
                    let base = first + (i as f64) * step;
                    for sub in 1..sub_divs {
                        let u_val = base + step * (sub as f64) / (sub_divs as f64);
                        if let Some(norm) = norm_from_phys_x((u_val - b) / a) {
                            if norm > 0.002 && norm < 0.998 {
                                minor_norms.push(norm);
                            }
                        }
                    }
                }
            }
        }
        _ => {
            return json!({
                "active": false,
                "mode": "none",
                "label": "",
                "ticks": [],
                "minor_ticks": [],
            });
        }
    }

    // Sort left-to-right on screen and prune ticks that crowd nonlinearly (e.g. 1000/T).
    candidate_ticks.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut filtered = Vec::new();
    let mut last_norm: Option<f64> = None;
    for (norm, u_val, label) in candidate_ticks {
        if last_norm.is_none_or(|prev| (norm - prev).abs() >= MIN_TOP_TICK_SPACING_NORM) {
            filtered.push(json!({
                "value": u_val,
                "norm": norm,
                "label": label,
            }));
            last_norm = Some(norm);
        }
    }

    let resolved_label = if !custom_title.trim().is_empty() {
        custom_title.trim().to_string()
    } else {
        default_label
    };

    json!({
        "active": !filtered.is_empty(),
        "mode": mode,
        "label": resolved_label,
        "ticks": filtered,
        "minor_ticks": minor_norms,
    })
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs:928-1417
// Source file SHA-256: fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6
fn compute_axis_plan_impl(
    request: &Value,
    units: &dyn crate::units::UnitResolver,
) -> Result<Value, String> {
    let chart_type = request["chart_type"].as_str().unwrap_or("line_markers");
    let x_is_numeric = request["x_is_numeric"].as_bool().unwrap_or(false);
    let x_unit = request["x_unit"].as_str().unwrap_or("");
    let lang = request["lang"].as_str().unwrap_or("TR");
    let nice_x_ticks = request["nice_x_ticks"].as_bool().unwrap_or(false);
    let tight = request["tight_bounds"].as_bool().unwrap_or(false);

    let log_x = request["log_x"].as_bool().unwrap_or(false);
    let log_y = request["log_y"].as_bool().unwrap_or(false);
    let log_y2 = request["log_y2"].as_bool().unwrap_or(false);
    let reverse_x = request["reverse_x"].as_bool().unwrap_or(false);
    let reverse_y = request["reverse_y"].as_bool().unwrap_or(false);
    let minor_ticks = request["minor_ticks"].as_bool().unwrap_or(false);
    let log_superscript = request
        .get("log_superscript")
        .and_then(Value::as_bool)
        .unwrap_or(true);

    let y_break_mode = request["y_break_mode"].as_str().unwrap_or("none");
    let y_break_start = request["y_break_start"].as_f64().filter(|v| v.is_finite());
    let y_break_end = request["y_break_end"].as_f64().filter(|v| v.is_finite());

    let y2_title = request["y2_title"].as_str().unwrap_or("");
    let y2_names: HashSet<String> = request["y2_series"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let top_x_mode = request["top_x_mode"].as_str().unwrap_or("none");
    let top_x_scale = request
        .get("top_x_scale")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite() && v.abs() > 1e-12)
        .unwrap_or(1.0);
    let top_x_offset = request
        .get("top_x_offset")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .unwrap_or(0.0);
    let top_x_title = request["top_x_title"].as_str().unwrap_or("");

    let user_bounds: Option<[f64; 4]> = request
        .get("user_bounds")
        .and_then(|v| serde_json::from_value::<[f64; 4]>(v.clone()).ok())
        .filter(|[x0, x1, y0, y1]| {
            [x0, x1, y0, y1].iter().all(|c| c.is_finite()) && x0 < x1 && y0 < y1
        });

    let mut active_series = Vec::new();
    if let Some(arr) = request["series"].as_array() {
        for item in arr {
            if item.get("enabled").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let name = item["name"].as_str().unwrap_or("").to_string();
            let mut points = Vec::new();
            if let Some(pts) = item["points"].as_array() {
                for pt in pts {
                    if let Some(y) = pt["y"].as_f64().filter(|v| v.is_finite()) {
                        let x = pt["x"].as_f64().filter(|v| v.is_finite());
                        let col_index = pt["col_index"].as_u64().unwrap_or(0) as usize;
                        let err_low = pt["err_low"].as_f64().filter(|v| v.is_finite());
                        let err_high = pt["err_high"].as_f64().filter(|v| v.is_finite());
                        points.push(PointSample {
                            x,
                            y,
                            col_index,
                            err_low,
                            err_high,
                            x_error: ["x_err_low", "x_err_high"]
                                .map(|key| pt[key].as_f64().filter(|v| v.is_finite())),
                        });
                    }
                }
            }
            active_series.push(SeriesSample { name, points });
        }
    }

    let x_categories: Vec<String> = request["x_categories"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|v| v.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();

    let x_positions: Vec<Option<f64>> = request["x_positions"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|v| v.as_f64().filter(|f| f.is_finite()))
                .collect()
        })
        .unwrap_or_default();

    let is_matrix_surface = matches!(chart_type, "heatmap" | "contour" | "surface_3d");
    let supports_y2 = !is_matrix_surface && chart_type != "stacked_bar";
    let use_log_x = log_x && x_is_numeric && !is_matrix_surface;
    let use_log_y = log_y && !is_matrix_surface && chart_type != "stacked_bar";

    // Partition series into Y1 and Y2.
    let mut y1_series: Vec<&SeriesSample> = Vec::new();
    let mut y2_series_active: Vec<&SeriesSample> = Vec::new();
    for s in &active_series {
        if supports_y2 && y2_names.contains(&s.name) {
            y2_series_active.push(s);
        } else {
            y1_series.push(s);
        }
    }
    let y2_active = !y2_series_active.is_empty();
    let use_log_y2 = y2_active && log_y2;

    // 1. Compute X domain & omitted non-positive X points.
    let mut omitted_log_x = 0usize;
    let auto_x: [f64; 2] = if x_is_numeric {
        let mut xs = Vec::new();
        for s in &active_series {
            for pt in &s.points {
                if let Some(xv) = pt.x {
                    if use_log_x {
                        if xv > 0.0 {
                            xs.push(xv.log10());
                        } else {
                            omitted_log_x += 1;
                        }
                    } else {
                        xs.push(xv);
                    }
                    if !use_log_x || xv > 0. {
                        xs.extend(pt.x_error.into_iter().flatten()
                            .filter(|x| !use_log_x || *x > 0.)
                            .map(|x| if use_log_x { x.log10() } else { x }));
                    }
                }
            }
        }
        if xs.is_empty() {
            for xv in x_positions.iter().flatten() {
                if use_log_x {
                    if *xv > 0.0 {
                        xs.push(xv.log10());
                    }
                } else {
                    xs.push(*xv);
                }
            }
        }
        if xs.is_empty() {
            if use_log_x {
                [0.0, 2.0]
            } else {
                [0.0, 1.0]
            }
        } else {
            let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            if (max_x - min_x).abs() < 1e-12 {
                if use_log_x {
                    [min_x - 0.5, max_x + 0.5]
                } else {
                    [min_x - 1.0, max_x + 1.0]
                }
            } else {
                let span = max_x - min_x;
                let bar = matches!(chart_type, "grouped_bar" | "stacked_bar");
                if tight && !bar {
                    [min_x, max_x]
                } else if use_log_x {
                    let pad = if bar { span * 0.14 } else { span * 0.06 };
                    [min_x - pad, max_x + pad]
                } else if !bar && nice_x_ticks {
                    let (ticks, _, _) = nice_ticks_with_step(min_x, max_x, 6);
                    let lo = ticks.first().copied().unwrap_or(min_x).min(min_x);
                    let hi = ticks.last().copied().unwrap_or(max_x).max(max_x);
                    [lo, hi]
                } else {
                    let pad = if bar { span * 0.14 } else { span * 0.06 };
                    [min_x - pad, max_x + pad]
                }
            }
        }
    } else {
        let n_cats = x_categories
            .len()
            .max(
                active_series
                    .iter()
                    .map(|s| s.points.len())
                    .max()
                    .unwrap_or(1),
            )
            .max(1);
        [-0.45, (n_cats - 1) as f64 + 0.45]
    };

    // 2. Compute Y1 values & domain.
    let mut y1_values = Vec::new();
    if chart_type == "stacked_bar" {
        let n_cols = x_categories.len().max(1);
        for col in 0..n_cols {
            let mut pos_sum = 0.0;
            let mut neg_sum = 0.0;
            for s in &y1_series {
                for pt in &s.points {
                    if pt.col_index == col {
                        if pt.y >= 0.0 {
                            pos_sum += pt.y;
                        } else {
                            neg_sum += pt.y;
                        }
                    }
                }
            }
            y1_values.push(pos_sum);
            if neg_sum < 0.0 {
                y1_values.push(neg_sum);
            }
        }
    } else {
        for s in &y1_series {
            for pt in &s.points {
                if !use_log_x || pt.x.is_some_and(|xv| xv > 0.0) {
                    y1_values.push(pt.y);
                    if let Some(lo) = pt.err_low {
                        if !use_log_y || lo > 0.0 {
                            y1_values.push(lo);
                        }
                    }
                    if let Some(hi) = pt.err_high {
                        if !use_log_y || hi > 0.0 {
                            y1_values.push(hi);
                        }
                    }
                }
            }
        }
    }

    let (mut auto_y, omitted_log_y) = compute_y_domain(&y1_values, chart_type, use_log_y, tight);

    // 3. Evaluate Broken Y1 Axis (linear non-matrix).
    let mut y_break: Option<YBreakPlan> = None;
    let mut break_note = String::new();
    if !use_log_y && !is_matrix_surface {
        let candidate_y = user_bounds.map(|[_, _, y0, y1]| [y0, y1]).unwrap_or(auto_y);
        match y_break_mode {
            "auto" => {
                if let Some((plan, refined_y)) =
                    detect_auto_y_break(&y1_values, candidate_y[0], candidate_y[1])
                {
                    y_break = Some(plan);
                    if user_bounds.is_none() {
                        auto_y = refined_y;
                    }
                } else {
                    break_note = if lang == "EN" {
                        "Auto Y-break: no large outlier gap detected.".into()
                    } else {
                        "Otomatik Y kırılma: belirgin uç değer boşluğu bulunamadı.".into()
                    };
                }
            }
            "manual" => {
                if let (Some(s), Some(e)) = (y_break_start, y_break_end) {
                    if s < e {
                        let mut y_lo = candidate_y[0];
                        let mut y_hi = candidate_y[1];
                        if user_bounds.is_none() {
                            if y_lo >= s {
                                y_lo = s - (e - s).abs().max(1.0) * 0.25;
                            }
                            if y_hi <= e {
                                y_hi = e + (e - s).abs().max(1.0) * 0.25;
                            }
                            auto_y = [y_lo, y_hi];
                        }
                        if y_lo < s && e < y_hi {
                            let lower_count = y1_values.iter().filter(|&&v| v <= s).count().max(1);
                            let upper_count = y1_values.iter().filter(|&&v| v >= e).count().max(1);
                            let share = (lower_count as f64) / ((lower_count + upper_count) as f64);
                            let gap_fraction = 0.065;
                            let lower_fraction =
                                (1.0 - gap_fraction) * (0.5 * 0.50 + 0.5 * share).clamp(0.30, 0.70);
                            y_break = Some(YBreakPlan {
                                start: s,
                                end: e,
                                lower_fraction,
                                gap_fraction,
                            });
                        } else {
                            break_note = if lang == "EN" {
                                "Manual Y-break lies outside the visible Y range.".into()
                            } else {
                                "Manuel Y kırılma aralığı görünür Y sınırları dışında.".into()
                            };
                        }
                    } else {
                        break_note = if lang == "EN" {
                            "Manual Y-break requires Start < End.".into()
                        } else {
                            "Manuel Y kırılma için Başlangıç < Bitiş olmalı.".into()
                        };
                    }
                } else {
                    break_note = if lang == "EN" {
                        "Enter Start and End values for manual Y-break.".into()
                    } else {
                        "Manuel Y kırılma için Başlangıç ve Bitiş girin.".into()
                    };
                }
            }
            _ => {}
        }
    }

    let workbook_y_padding = request["workbook_y_padding"].as_array();
    if let Some(padding) =
        workbook_y_padding.filter(|padding| padding.len() == 2 && !use_log_y && y_break.is_none())
    {
        if request["workbook_axis_zero_origin"]["y"] == true {
            pin_axis_origin(&mut auto_y);
        }
        let span = auto_y[1] - auto_y[0];
        let bottom = if auto_y[0] == 0. {
            0.
        } else {
            padding[0].as_f64().unwrap_or(0.).clamp(0., 50.)
        };
        let top = padding[1].as_f64().unwrap_or(0.).clamp(0., 50.);
        let padded = [
            auto_y[0] - span * (bottom / 100.),
            auto_y[1] + span * (top / 100.),
        ];
        if padded.iter().all(|limit| limit.is_finite()) && (padded[1] - padded[0]).is_finite() {
            auto_y = padded;
        }
    }
    let mut x_domain = user_bounds.map(|[x0, x1, _, _]| [x0, x1]).unwrap_or(auto_x);
    let mut y_domain = user_bounds.map(|[_, _, y0, y1]| [y0, y1]).unwrap_or(auto_y);
    if user_bounds.is_none() {
        if request["workbook_axis_zero_origin"]["x"] == true && x_is_numeric && !use_log_x {
            pin_axis_origin(&mut x_domain);
        }
        if request["workbook_axis_zero_origin"]["y"] == true && !use_log_y {
            pin_axis_origin(&mut y_domain);
        }
    }

    let tick_settings = &request["workbook_axis_tick_settings"];
    // 4. Build X ticks (numeric linear, numeric log, or categorical).
    let (x_ticks, x_minor_ticks) = if x_is_numeric {
        if use_log_x {
            build_log_ticks(x_domain[0], x_domain[1], reverse_x, log_superscript)
        } else {
            build_workbook_linear_ticks(x_domain, reverse_x, minor_ticks, tick_settings, "x")
        }
    } else {
        let span = (x_domain[1] - x_domain[0]).max(1e-12);
        let mut ticks = Vec::new();
        for (idx, cat) in x_categories.iter().enumerate() {
            let pos = idx as f64;
            if pos >= x_domain[0] - 0.5 && pos <= x_domain[1] + 0.5 {
                let u = ((pos - x_domain[0]) / span).clamp(0.0, 1.0);
                let norm = if reverse_x { 1.0 - u } else { u };
                ticks.push(json!({
                    "value": pos,
                    "coord": pos,
                    "norm": norm,
                    "label": cat,
                }));
            }
        }
        (ticks, Vec::new())
    };

    // 5. Build Y1 ticks (log, broken linear, or standard linear).
    let (y_ticks, y_minor_ticks) = if use_log_y {
        build_log_ticks(y_domain[0], y_domain[1], reverse_y, log_superscript)
    } else if let Some(plan) = y_break {
        build_broken_y_ticks(y_domain[0], y_domain[1], plan, reverse_y, minor_ticks)
    } else {
        build_workbook_linear_ticks(y_domain, reverse_y, minor_ticks, tick_settings, "y")
    };

    // 6. Compute Y2 domain & ticks when Dual Y is active.
    let mut omitted_log_y2 = 0usize;
    let y2_json = if y2_active {
        let mut y2_vals = Vec::new();
        for s in &y2_series_active {
            for pt in &s.points {
                if !use_log_x || pt.x.is_some_and(|xv| xv > 0.0) {
                    y2_vals.push(pt.y);
                    if let Some(lo) = pt.err_low {
                        if !use_log_y2 || lo > 0.0 {
                            y2_vals.push(lo);
                        }
                    }
                    if let Some(hi) = pt.err_high {
                        if !use_log_y2 || hi > 0.0 {
                            y2_vals.push(hi);
                        }
                    }
                }
            }
        }
        let (y2_domain, omitted) = compute_y_domain(&y2_vals, chart_type, use_log_y2, tight);
        omitted_log_y2 = omitted;
        let (y2_ticks, y2_minor) = if use_log_y2 {
            build_log_ticks(y2_domain[0], y2_domain[1], reverse_y, log_superscript)
        } else {
            build_linear_ticks(y2_domain[0], y2_domain[1], 6, reverse_y, minor_ticks)
        };
        let suggested_label = if !y2_title.trim().is_empty() {
            y2_title.trim().to_string()
        } else if y2_series_active.len() == 1 {
            if use_log_y2 {
                format!("{} (log₁₀)", y2_series_active[0].name)
            } else {
                y2_series_active[0].name.clone()
            }
        } else if lang == "EN" {
            if use_log_y2 {
                "Right Y (log₁₀)".into()
            } else {
                "Right Y".into()
            }
        } else if use_log_y2 {
            "Sağ Y (log₁₀)".into()
        } else {
            "Sağ Y".into()
        };
        json!({
            "active": true,
            "use_log": use_log_y2,
            "domain": y2_domain,
            "ticks": y2_ticks,
            "minor_ticks": y2_minor,
            "label": suggested_label,
            "series": y2_series_active.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
        })
    } else {
        json!({
            "active": false,
            "use_log": false,
            "domain": [0.0, 1.0],
            "ticks": [],
            "minor_ticks": [],
            "label": "",
            "series": [],
        })
    };

    // 7. Secondary Top X axis.
    let top_x_json = if x_is_numeric && chart_type != "heatmap" {
        build_top_x_axis(
            units,
            top_x_mode,
            top_x_scale,
            top_x_offset,
            top_x_title,
            x_unit,
            lang,
            x_domain,
            use_log_x,
            reverse_x,
            minor_ticks,
        )
    } else {
        json!({
            "active": false,
            "mode": "none",
            "label": "",
            "ticks": [],
            "minor_ticks": [],
        })
    };

    let y_break_json = if let Some(plan) = y_break {
        json!({
            "active": true,
            "mode": y_break_mode,
            "start": plan.start,
            "end": plan.end,
            "lower_fraction": plan.lower_fraction,
            "gap_fraction": plan.gap_fraction,
            "upper_fraction": plan.upper_fraction(),
            "note": "",
        })
    } else {
        json!({
            "active": false,
            "mode": y_break_mode,
            "start": y_break_start,
            "end": y_break_end,
            "lower_fraction": 1.0,
            "gap_fraction": 0.0,
            "upper_fraction": 0.0,
            "note": break_note,
        })
    };

    Ok(json!({
        "tight_bounds": tight,
        "auto_bounds": [auto_x[0], auto_x[1], auto_y[0], auto_y[1]],
        "x_domain": x_domain,
        "y_domain": y_domain,
        "use_log_x": use_log_x,
        "use_log_y": use_log_y,
        "reverse_x": reverse_x,
        "reverse_y": reverse_y,
        "x_ticks": x_ticks,
        "x_minor_ticks": x_minor_ticks,
        "y_ticks": y_ticks,
        "y_minor_ticks": y_minor_ticks,
        "y_break": y_break_json,
        "y2": y2_json,
        "top_x": top_x_json,
        "omitted_nonpositive": {
            "x": omitted_log_x,
            "y": omitted_log_y,
            "y2": omitted_log_y2,
        }
    }))
}

/// Plan axes with the host's temperature catalog. Domain notes remain JSON.
pub fn compute_axis_plan(
    request: &Value,
    units: &dyn crate::units::UnitResolver,
) -> crate::Result<Value> {
    let mut plan = compute_axis_plan_impl(request, units).map_err(crate::Error::Axes)?;
    if let Some(powers) = request["workbook_axis_powers"].as_object() {
        let digits = request["axis_tick_digits"].as_u64().unwrap_or(4) as usize;
        for (axis, eligible) in [
            (
                "x",
                request["x_is_numeric"] == true && plan["use_log_x"] != true,
            ),
            ("y", plan["use_log_y"] != true),
        ] {
            if !eligible {
                continue;
            }
            let domain = &plan[format!("{axis}_domain")];
            let low = domain[0].as_f64().unwrap_or_default();
            let high = domain[1].as_f64().unwrap_or_default();
            let manual = powers.get(axis).and_then(Value::as_i64);
            let mut power = manual
                .unwrap_or_else(|| automatic_scientific_power(low, high))
                .clamp(-12, 12) as i32;
            let mut offset = None;
            if let Some(ticks) = plan[format!("{axis}_ticks")].as_array_mut() {
                let labels: Vec<_> = ticks
                    .iter()
                    .filter_map(|tick| {
                        let value = tick["value"].as_f64()?;
                        let label = if power == 0 {
                            tick["label"].as_str().unwrap_or_default().to_owned()
                        } else {
                            main_tick_label(value, power, digits)
                        };
                        Some((value, label))
                    })
                    .collect();
                if low != 0.
                    && labels
                        .windows(2)
                        .any(|pair| pair[0].0 != pair[1].0 && pair[0].1 == pair[1].1)
                {
                    offset = Some(low);
                    if manual.is_none() {
                        power = automatic_scientific_power(0., high - low) as i32;
                    }
                }
                if power != 0 || offset.is_some() {
                    for tick in ticks {
                        if let Some(value) = tick["value"].as_f64() {
                            tick["label"] = json!(main_tick_label(
                                value - offset.unwrap_or_default(),
                                power,
                                digits
                            ));
                        }
                    }
                }
            }
            plan["workbook_axis_powers"][axis] = json!(power);
            if let Some(offset) = offset {
                plan["workbook_axis_offsets"][axis] = json!(format!("{offset:+}"));
            }
        }
    }
    Ok(plan)
}

#[cfg(test)]
use crate::test_units::TestUnits;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_axes.rs:1418-1633
// Source file SHA-256: fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6
#[cfg(test)]
mod tests {
    #[test]
    fn linear_axis_extrema_skip_invalid_observations_and_include_vertical_errors() {
        let mut bounds = super::LinearAxisExtrema::default();
        bounds.add_point(Some(999.), f64::NAN, [Some(-999.), Some(999.)]);
        bounds.add_point(Some(-0.), 8., [Some(4.), Some(11.)]);
        bounds.add_point(Some(0.), 6., [Some(f64::INFINITY), None]);
        bounds.add_point(None, 2., [None, Some(7.)]);
        assert_eq!(bounds.x.unwrap().map(f64::to_bits), [(-0_f64).to_bits(); 2]);
        assert_eq!(bounds.y, Some([2., 11.]));
    }

    #[test]
    fn replicate_axis_extents_preserve_band_and_chart_direction_rules() {
        use super::replicate_error_policy;

        let x_only = replicate_error_policy("mean_xy", "line", "bars", None, Some("x"));
        assert!(x_only.horizontal_extent && !x_only.vertical_extent);
        let band = replicate_error_policy("mean_xy", "line", "both", None, Some("x"));
        assert!(band.horizontal_extent && band.vertical_extent);
        let no_bars = replicate_error_policy("mean_xy", "scatter", "both", Some(false), Some("y"));
        assert!(!no_bars.bars_visible && !no_bars.horizontal_extent && no_bars.vertical_extent);
        let grouped = replicate_error_policy("mean_xy", "grouped_bar", "bars", None, Some("x"));
        assert!(!grouped.uses_saved_direction && grouped.vertical_extent);
    }

    #[test]
    fn cartesian_grid_preserves_tick_order_and_uses_actual_major_spacing() {
        let (major, minor) = super::cartesian_linear_ticks(0.1, 1.1, 6, 0.36, 2);
        assert_eq!(major, [0.36, 0.72, 1.08]);
        assert_eq!(minor, super::fixed_axis_ticks(0.1, 1.1, major[1] - major[0], 2).1);
        assert_eq!(
            super::cartesian_linear_ticks(0., 0., 6, 0., 0).0,
            [-1., -0.5, 0., 0.5, 1.]
        );
        assert_eq!(
            super::cartesian_log_ticks(-0.1, 1., true).unwrap(),
            [(0., true), (2.0_f64.log10(), false), (5.0_f64.log10(), false), (1., true)]
        );
        assert_eq!(super::cartesian_category_ticks(0.6, 7.5, 9, 3), [3, 6]);
    }

    #[test]
    fn workbook_power_only_changes_eligible_tick_text() {
        let mut input = json!({"x_is_numeric": true, "series": [{"enabled": true,
            "points": [{"x": 10000., "y": 1.}, {"x": 40000., "y": 10.}]}]});
        let original = super::compute_axis_plan(&input, &TestUnits).unwrap();
        input["workbook_axis_powers"] = json!({"x": null, "y": -1});
        let scaled = super::compute_axis_plan(&input, &TestUnits).unwrap();
        assert_eq!(scaled["workbook_axis_powers"], json!({"x": 4, "y": -1}));
        assert_eq!(scaled["x_domain"], original["x_domain"]);
        assert_eq!(scaled["y_domain"], original["y_domain"]);
        assert_ne!(
            scaled["x_ticks"][0]["label"],
            original["x_ticks"][0]["label"]
        );
        input["log_y"] = json!(true);
        input["x_is_numeric"] = json!(false);
        let excluded = super::compute_axis_plan(&input, &TestUnits).unwrap();
        assert!(excluded.get("workbook_axis_powers").is_none());
    }

    #[test]
    fn workbook_ticks_distinguish_small_changes_on_a_large_origin() {
        let input = json!({"x_is_numeric": true, "workbook_axis_powers": {"x": null},
            "user_bounds": [1e12, 1e12 + 1., 0., 1.], "series": [{"enabled": true,
            "points": [{"x": 1e12, "y": 0.}, {"x": 1e12 + 1., "y": 1.}]}]});
        let plan = super::compute_axis_plan(&input, &TestUnits).unwrap();
        assert_eq!(plan["x_domain"], json!([1e12, 1e12 + 1.]));
        assert_eq!(plan["workbook_axis_offsets"]["x"], "+1000000000000");
        assert_eq!(plan["workbook_axis_powers"]["x"], 0);
        let ticks = plan["x_ticks"].as_array().unwrap();
        assert!(ticks.len() > 2);
        assert!(ticks
            .windows(2)
            .all(|pair| pair[0]["label"] != pair[1]["label"]));
    }

    #[test]
    fn main_grid_uses_counts_for_small_large_and_proportional_domains() {
        let config = json!({"x_tick":5.,"y_tick":0.});
        let (ticks, minor) = super::main_grid_ticks(&config, "x", 0., 0.6, 800., 500.);
        assert_eq!(ticks.len(), 7);
        assert!((ticks[5] - 0.5).abs() < 1e-12);
        assert!(!minor.is_empty());
        let (large, _) = super::main_grid_ticks(&config, "x", 0., 600_000., 800., 500.);
        assert_eq!(large.len(), ticks.len());
        let config = json!({"grid_proportional":true,"x_grid_divisions":4});
        let (ticks, _) = super::main_grid_ticks(&config, "x", 0.13, 0.73, 800., 500.);
        assert_eq!(ticks.len(), 5);
        assert_eq!(ticks[0], 0.13);
        assert_eq!(ticks[4], 0.73);
        assert!(
            super::main_grid_ticks(&config, "x", f64::NAN, 1., 800., 500.)
                .0
                .is_empty()
        );
    }
    use super::*;

    fn dislocation_request() -> Value {
        json!({
            "chart_type": "line_markers",
            "x_is_numeric": true,
            "x_unit": "K",
            "x_positions": [300.0, 600.0, 900.0],
            "x_categories": ["300K", "600K", "900K"],
            "lang": "TR",
            "series": [
                {"name": "P20", "enabled": true, "points": [
                    {"x": 300.0, "y": 524.0, "col_index": 0},
                    {"x": 600.0, "y": 8.0, "col_index": 1},
                    {"x": 900.0, "y": 0.0, "col_index": 2}
                ]},
                {"name": "P40", "enabled": true, "points": [
                    {"x": 300.0, "y": 327.0, "col_index": 0},
                    {"x": 600.0, "y": 9.0, "col_index": 1},
                    {"x": 900.0, "y": 0.0, "col_index": 2}
                ]},
                {"name": "P80", "enabled": true, "points": [
                    {"x": 300.0, "y": 149.0, "col_index": 0},
                    {"x": 600.0, "y": 0.0, "col_index": 1},
                    {"x": 900.0, "y": 0.0, "col_index": 2}
                ]},
                {"name": "P120", "enabled": true, "points": [
                    {"x": 300.0, "y": 52.0, "col_index": 0},
                    {"x": 600.0, "y": 0.0, "col_index": 1},
                    {"x": 900.0, "y": 0.0, "col_index": 2}
                ]},
                {"name": "Single", "enabled": true, "points": [
                    {"x": 300.0, "y": 2649.0, "col_index": 0},
                    {"x": 600.0, "y": 163.0, "col_index": 1},
                    {"x": 900.0, "y": 0.0, "col_index": 2}
                ]}
            ]
        })
    }

    #[test]
    fn auto_y_break_isolates_dislocation_single_outlier() {
        let mut req = dislocation_request();
        req["y_break_mode"] = json!("auto");
        let plan = compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(plan["y_break"]["active"], true);
        let start = plan["y_break"]["start"].as_f64().unwrap();
        let end = plan["y_break"]["end"].as_f64().unwrap();
        let lower_frac = plan["y_break"]["lower_fraction"].as_f64().unwrap();
        assert!(start > 524.0 && start < 900.0, "unexpected start: {start}");
        assert!(end > 1800.0 && end < 2649.0, "unexpected end: {end}");
        assert!(
            lower_frac > 0.55,
            "lower cluster should get generous height: {lower_frac}"
        );
        let ticks = plan["y_ticks"].as_array().unwrap();
        assert!(ticks.iter().any(|t| t["segment"] == "lower"));
        assert!(ticks.iter().any(|t| t["segment"] == "upper"));
    }

    #[test]
    fn dual_y_separates_single_onto_right_axis_without_distorting_left() {
        let mut req = dislocation_request();
        req["y2_series"] = json!(["Single"]);
        let plan = compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(plan["y2"]["active"], true);
        let y1_hi = plan["y_domain"][1].as_f64().unwrap();
        let y2_hi = plan["y2"]["domain"][1].as_f64().unwrap();
        assert!(y1_hi < 650.0, "Y1 should fit P20=524 cleanly, got {y1_hi}");
        assert!(y2_hi > 2649.0, "Y2 should fit Single=2649, got {y2_hi}");
        assert_eq!(plan["y2"]["label"], "Single");
    }

    #[test]
    fn top_x_celsius_kelvin_and_arrhenius_generate_authentic_ticks() {
        let mut req = dislocation_request();
        req["top_x_mode"] = json!("celsius_kelvin");
        let c_plan = compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(c_plan["top_x"]["active"], true);
        assert_eq!(c_plan["top_x"]["label"], "Sıcaklık (°C)");
        let c_labels: Vec<&str> = c_plan["top_x"]["ticks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["label"].as_str())
            .collect();
        assert!(
            c_labels.contains(&"100") || c_labels.contains(&"200"),
            "got {c_labels:?}"
        );

        req["top_x_mode"] = json!("arrhenius");
        let a_plan = compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(a_plan["top_x"]["active"], true);
        assert_eq!(a_plan["top_x"]["label"], "1000 / T (K⁻¹)");
        let norms: Vec<f64> = a_plan["top_x"]["ticks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["norm"].as_f64())
            .collect();
        assert!(norms.len() >= 3);
        for pair in norms.windows(2) {
            assert!((pair[1] - pair[0]).abs() >= MIN_TOP_TICK_SPACING_NORM - 1e-9);
        }
    }

    #[test]
    fn log_scales_emit_decade_minor_ticks_and_superscripts_plus_reverse() {
        let mut req = dislocation_request();
        req["log_x"] = json!(true);
        req["log_y"] = json!(true);
        req["reverse_x"] = json!(true);
        req["reverse_y"] = json!(true);
        req["log_superscript"] = json!(true);
        let plan = compute_axis_plan(&req, &TestUnits).unwrap();
        assert_eq!(plan["use_log_x"], true);
        assert_eq!(plan["use_log_y"], true);
        assert!(!plan["x_minor_ticks"].as_array().unwrap().is_empty());
        assert!(!plan["y_minor_ticks"].as_array().unwrap().is_empty());
        let y_labels: Vec<&str> = plan["y_ticks"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["label"].as_str())
            .collect();
        assert!(
            y_labels.iter().any(|l| l.starts_with("10")),
            "got {y_labels:?}"
        );
        assert_eq!(plan["omitted_nonpositive"]["y"], 7);
        // With reverse_y, smaller coordinates map closer to norm=1.0 (top).
        let first_norm = plan["y_ticks"][0]["norm"].as_f64().unwrap();
        let last_norm = plan["y_ticks"].as_array().unwrap().last().unwrap()["norm"]
            .as_f64()
            .unwrap();
        assert!(first_norm > last_norm);
    }
}

#[cfg(test)]
mod temperature_unit_guard_tests {
    use super::*;

    fn top_axis(mode: &str, unit: &str) -> Value {
        build_top_x_axis(
            &TestUnits,
            mode,
            1.0,
            0.0,
            "",
            unit,
            "EN",
            [0.0, 500.0],
            false,
            false,
            false,
        )
    }

    #[test]
    fn kelvin_celsius_and_aliases_use_the_catalog_offset() {
        let from_kelvin = top_axis("celsius_kelvin", "K");
        assert_eq!(from_kelvin["active"], true);
        assert_eq!(from_kelvin["label"], "Temperature (°C)");
        for unit in ["°C", "degC", "Celsius", "℃"] {
            let axis = top_axis("celsius_kelvin", unit);
            assert_eq!(axis["active"], true, "{unit}");
            assert_eq!(axis["label"], "Temperature (K)", "{unit}");
        }
        assert_eq!(top_axis("celsius_kelvin", "")["label"], "Temperature (°C)");
    }

    #[test]
    fn incompatible_units_are_rejected_not_read_as_kelvin() {
        for unit in ["m", "C", "kg", "A"] {
            for mode in ["celsius_kelvin", "arrhenius"] {
                let axis = top_axis(mode, unit);
                assert_eq!(axis["active"], false, "{mode} {unit}");
                assert!(axis["unit_error"].as_str().is_some(), "{mode} {unit}");
                assert!(
                    axis["ticks"].as_array().unwrap().is_empty(),
                    "{mode} {unit}"
                );
            }
        }
    }

    #[test]
    fn non_temperature_modes_ignore_the_x_unit() {
        assert_eq!(top_axis("reciprocal", "m")["mode"], "reciprocal");
        assert!(top_axis("reciprocal", "m").get("unit_error").is_none());
    }

    #[test]
    fn fahrenheit_ticks_sit_at_the_kelvin_positions_of_their_values() {
        for unit in ["°F", "degF", "Fahrenheit"] {
            let axis = build_top_x_axis(
                &TestUnits,
                "celsius_kelvin",
                1.0,
                0.0,
                "",
                unit,
                "EN",
                [32.0, 212.0],
                false,
                false,
                true,
            );
            assert_eq!(axis["active"], true, "{unit}");
            assert_eq!(axis["label"], "Temperature (K)", "{unit}");
            let ticks = axis["ticks"].as_array().unwrap();
            assert!(ticks.len() >= 3, "{unit}");
            for tick in ticks {
                let kelvin: f64 = tick["label"].as_str().unwrap().parse().unwrap();
                // A tick must sit where that Kelvin value falls on the Fahrenheit axis.
                let fahrenheit = (kelvin - 273.15) * 9.0 / 5.0 + 32.0;
                let expected = (fahrenheit - 32.0) / 180.0;
                assert!(
                    (tick["norm"].as_f64().unwrap() - expected).abs() < 1e-9,
                    "{unit} {tick}"
                );
            }
        }
    }
}
/// Derive the Cartesian frame from font measurements supplied by the desktop renderer.
pub fn cartesian_margins(
    advanced: bool,
    sized_text: bool,
    title: bool,
    top_x: bool,
    gap: f64,
    [top_min, top_max]: [f64; 2],
    [tick_font, label_font, number_width]: [f64; 3],
    title_height: f64,
    right_labels: Option<f64>,
) -> ([f64; 4], f64, f64, f64) {
    let mut top: f64 = if title { 36. } else { 18. };
    if sized_text && title {
        top = top.max(title_height + 15.);
    }
    if advanced && top_x {
        top += 38.;
    }
    top = top.max(top_max.min(top_min.max(18.)));

    let mut left: f64 = 68.;
    let mut bottom: f64 = 52.;
    let mut tick_left = 4.;
    let mut tick_height = 18.;
    let mut label_height = 20.;
    if sized_text {
        tick_height = (tick_font + 2.).max(20.);
        label_height = label_font + 2.;
        if advanced {
            tick_left = label_font + 15.;
            bottom = bottom.max(tick_font + label_font + 25.);
        } else {
            tick_left = label_font + 13. + gap;
            left = left.max(tick_left + number_width + 15.);
            bottom = bottom.max(tick_font + label_font + 23. + gap);
        }
    }
    if advanced {
        bottom = (bottom + gap).max(0.);
        tick_left = (tick_left + gap).max(0.);
        left = left.max(tick_left + number_width + if sized_text { 15. } else { 12. });
    }
    let right = right_labels.map_or(22., |width| (width + label_font + 26.).max(68.));
    ([left, top, right, bottom], tick_left, tick_height, label_height)
}
