#![allow(dead_code)]
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:13-110
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
use crate::numeric::compensated;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[inline]
fn sum_slice(values: &[f64]) -> f64 {
    compensated(values.iter().copied())
}

const GAS_CONSTANT_KJ_MOL_K: f64 = 8.314_462_618e-3;

/// Exact two-sided 95% Student's t critical values t_{0.975, df} for df = 1..=30,
/// with high-order Cornish-Fisher expansion for df > 30 (max error < 1e-8).
fn student_t_95(df: usize) -> f64 {
    const TABLE: [f64; 30] = [
        12.706_204_736_4,
        4.302_652_729_9,
        3.182_446_305_3,
        2.776_445_105_2,
        2.570_581_835_6,
        2.446_911_851_1,
        2.364_624_251_6,
        2.306_004_135_2,
        2.262_157_162_8,
        2.228_138_852_0,
        2.200_985_160_1,
        2.178_812_829_7,
        2.160_368_656_5,
        2.144_786_687_9,
        2.131_449_545_5,
        2.119_905_299_2,
        2.109_815_577_8,
        2.100_922_040_2,
        2.093_024_054_4,
        2.085_963_447_3,
        2.079_613_844_7,
        2.073_873_067_9,
        2.068_657_610_4,
        2.063_898_561_6,
        2.059_538_552_8,
        2.055_529_438_6,
        2.051_830_516_5,
        2.048_407_141_8,
        2.045_229_642_1,
        2.042_272_456_3,
    ];
    if df == 0 {
        return 0.0;
    }
    if df <= TABLE.len() {
        return TABLE[df - 1];
    }
    let v = df as f64;
    let z: f64 = 1.959_963_984_540_054;
    let z2 = z * z;
    let z3 = z2 * z;
    let z5 = z3 * z2;
    let z7 = z5 * z2;
    z + (z3 + z) / (4.0 * v)
        + (5.0 * z5 + 16.0 * z3 + 3.0 * z) / (96.0 * v * v)
        + (3.0 * z7 + 19.0 * z5 + 17.0 * z3 - 15.0 * z) / (384.0 * v * v * v)
}

fn format_num(val: f64) -> String {
    if !val.is_finite() {
        return "—".into();
    }
    let abs_v = val.abs();
    if abs_v == 0.0 || abs_v < 1e-13 {
        return "0".into();
    }
    if abs_v >= 100_000.0 || abs_v < 1e-3 {
        let sci = format!("{val:.2e}");
        return sci
            .replace("e+0", "e")
            .replace("e+", "e")
            .replace("e-0", "e-");
    }
    if (val - val.round()).abs() < 1e-9 && abs_v < 100_000.0 {
        return format!("{}", val.round() as i64);
    }
    let s = if abs_v >= 100.0 {
        format!("{val:.2}")
    } else if abs_v >= 1.0 {
        format!("{val:.3}")
    } else {
        format!("{val:.4}")
    };
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn signed_term(val: f64, suffix: &str) -> String {
    let sign = if val >= 0.0 { "+" } else { "−" };
    format!(" {sign} {}{suffix}", format_num(val.abs()))
}

// ============================================================================
// 1. Replicate Series Grouping & Monotone PCHIP Bands
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:111-607
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
// ============================================================================

/// Extract a candidate base series name if `name` carries an explicit replicate suffix
/// such as `P20-1`, `P20_2`, `P20 #3`, `P20 (2)`, `P20 [1]`, `P20-R1`, `P20_rep2`, `P20 S1`.
/// Never strips bare alphanumerics without a separator (so `P20, P40, P80, P120` stay distinct)
/// and never strips metallurgical temper codes like `-T4` / `-T6`.
fn candidate_replicate_base(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    // 1. Parenthesized or bracketed replicate index: "P20 (2)" or "P20 [1]"
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(without_close) = trimmed.strip_suffix(close) {
            if let Some(open_pos) = without_close.rfind(open) {
                let base = without_close[..open_pos].trim();
                let inside = without_close[open_pos + 1..].trim();
                if !base.is_empty() && is_replicate_tag(inside) {
                    return base.to_string();
                }
            }
        }
    }

    // 2. Separator (`-`, `–`, `_`, `#`, ` `) followed by a replicate tag (`1`, `R1`, `rep2`, `S1`, `N1`)
    for sep in ['-', '–', '_', '#'] {
        if let Some(pos) = trimmed.rfind(sep) {
            let base = trimmed[..pos].trim();
            let tail = trimmed[pos + sep.len_utf8()..].trim();
            if !base.is_empty() && is_replicate_tag(tail) {
                return base.to_string();
            }
        }
    }

    // 3. Whitespace + explicit replicate prefix (`P20 R1`, `P20 rep2`, `P20 #2`, `P20 numune 1`)
    if let Some(space_pos) = trimmed.rfind(char::is_whitespace) {
        let base = trimmed[..space_pos].trim();
        let tail = trimmed[space_pos..].trim();
        if !base.is_empty() && is_explicit_prefixed_replicate_tag(tail) {
            return base.to_string();
        }
    }

    trimmed.to_string()
}

fn is_small_positive_index(digits: &str) -> bool {
    !digits.is_empty()
        && digits.len() <= 3
        && digits.chars().all(|c| c.is_ascii_digit())
        && digits.parse::<u32>().is_ok_and(|v| v >= 1)
}

fn is_replicate_tag(tag: &str) -> bool {
    if is_small_positive_index(tag) {
        return true;
    }
    is_explicit_prefixed_replicate_tag(tag)
}

fn is_explicit_prefixed_replicate_tag(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    for prefix in ["rep", "numune", "sample", "spec", "run", "r", "s", "n", "#"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let rest = rest.trim_start_matches(['-', '_', ' ', '#']);
            if is_small_positive_index(rest) {
                return true;
            }
        }
    }
    false
}

/// Fritsch-Carlson monotone piecewise cubic Hermite interpolation (PCHIP).
fn pchip_eval(xs: &[f64], ys: &[f64], sample_count: usize) -> Vec<[f64; 2]> {
    let n = xs.len();
    if n < 2 || ys.len() != n {
        return xs
            .iter()
            .copied()
            .zip(ys.iter().copied())
            .map(|(x, y)| [x, y])
            .collect();
    }
    let mut pairs: Vec<(f64, f64)> = xs
        .iter()
        .copied()
        .zip(ys.iter().copied())
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    pairs.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-12);
    let m = pairs.len();
    if m < 2 {
        return pairs.into_iter().map(|(x, y)| [x, y]).collect();
    }
    if m == 2 {
        return vec![[pairs[0].0, pairs[0].1], [pairs[1].0, pairs[1].1]];
    }

    let mut h = Vec::with_capacity(m - 1);
    let mut delta = Vec::with_capacity(m - 1);
    for i in 0..m - 1 {
        let hi = (pairs[i + 1].0 - pairs[i].0).max(1e-12);
        h.push(hi);
        delta.push((pairs[i + 1].1 - pairs[i].1) / hi);
    }

    let mut d = vec![0.0; m];
    let endpoint_slope = |h0: f64, h1: f64, d0: f64, d1: f64| -> f64 {
        let mut s = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
        if s * d0 <= 0.0 {
            s = 0.0;
        } else if d0 * d1 <= 0.0 && s.abs() > 3.0 * d0.abs() {
            s = 3.0 * d0;
        }
        s
    };
    d[0] = endpoint_slope(h[0], h[1], delta[0], delta[1]);
    d[m - 1] = endpoint_slope(h[m - 2], h[m - 3], delta[m - 2], delta[m - 3]);
    for i in 1..m - 1 {
        if delta[i - 1] * delta[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            d[i] = (w1 + w2) / (w1 / delta[i - 1] + w2 / delta[i]);
        } else {
            d[i] = 0.0;
        }
    }

    let total_samples = sample_count.max(16);
    let x_start = pairs[0].0;
    let x_end = pairs[m - 1].0;
    let mut out = Vec::with_capacity(total_samples);
    let mut seg = 0usize;
    for k in 0..total_samples {
        let t_global = k as f64 / (total_samples - 1) as f64;
        let xq = x_start + t_global * (x_end - x_start);
        while seg + 2 < m && xq > pairs[seg + 1].0 {
            seg += 1;
        }
        let hi = h[seg];
        let t = ((xq - pairs[seg].0) / hi).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let yq =
            h00 * pairs[seg].1 + h10 * hi * d[seg] + h01 * pairs[seg + 1].1 + h11 * hi * d[seg + 1];
        out.push([xq, yq]);
    }
    out
}

#[derive(Clone, Debug)]
pub(super) struct RawPoint {
    pub(super) col_index: usize,
    pub(super) x_label: String,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) raw_y: f64,
    pub(super) share_pct: f64,
}

#[derive(Clone, Debug)]
pub(super) struct RawSeries {
    pub(super) name: String,
    pub(super) enabled: bool,
    pub(super) points: Vec<RawPoint>,
}

pub(super) fn parse_raw_series(request: &Value) -> Vec<RawSeries> {
    let mut out = Vec::new();
    let Some(arr) = request["series"].as_array() else {
        return out;
    };
    for item in arr {
        let name = item["name"].as_str().unwrap_or("").to_string();
        let enabled = item.get("enabled").and_then(Value::as_bool).unwrap_or(true);
        let mut points = Vec::new();
        if let Some(pts) = item["points"].as_array() {
            for pt in pts {
                let Some(y) = pt["y"].as_f64().filter(|v| v.is_finite()) else {
                    continue;
                };
                let col_index = pt["col_index"].as_u64().unwrap_or(0) as usize;
                let x = pt["x"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .unwrap_or(col_index as f64);
                let raw_y = pt["raw_y"].as_f64().filter(|v| v.is_finite()).unwrap_or(y);
                let share_pct = pt["share_pct"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0);
                let x_label = pt["x_label"].as_str().unwrap_or("").to_string();
                points.push(RawPoint {
                    col_index,
                    x_label,
                    x,
                    y,
                    raw_y,
                    share_pct,
                });
            }
        }
        out.push(RawSeries {
            name,
            enabled,
            points,
        });
    }
    out
}

pub(super) fn aggregate_replicates(
    raw_series: &[RawSeries],
    replicate_mode: &str,
    x_is_numeric: bool,
    y2_names: &HashSet<String>,
    tr: bool,
) -> (Vec<RawSeries>, Vec<Value>, Vec<String>, Value) {
    // Count how many series map to each normalized candidate base name.
    let candidates: Vec<String> = raw_series
        .iter()
        .map(|s| candidate_replicate_base(&s.name))
        .collect();
    let mut base_counts: HashMap<String, usize> = HashMap::new();
    for base in &candidates {
        *base_counts.entry(base.to_lowercase()).or_insert(0) += 1;
    }

    // Preserve first-appearance group order.
    let mut group_order: Vec<String> = Vec::new();
    let mut group_display_base: HashMap<String, String> = HashMap::new();
    let mut group_members: HashMap<String, Vec<usize>> = HashMap::new();

    for (idx, s) in raw_series.iter().enumerate() {
        let cand = &candidates[idx];
        let cand_key = cand.to_lowercase();
        let key = if base_counts.get(&cand_key).copied().unwrap_or(0) >= 2 {
            cand_key
        } else {
            format!("__single__{idx}__{}", s.name.to_lowercase())
        };
        if !group_members.contains_key(&key) {
            group_order.push(key.clone());
            let canonical_name = if key.starts_with("__single__") {
                s.name.clone()
            } else {
                cand.clone()
            };
            group_display_base.insert(key.clone(), canonical_name);
        }
        group_members.entry(key).or_default().push(idx);
    }

    let mut grouped_series_count = 0usize;
    let mut effective_raw = Vec::with_capacity(group_order.len());
    let mut effective_json = Vec::with_capacity(group_order.len());
    let mut effective_y2 = Vec::new();

    for key in &group_order {
        let member_indices = &group_members[key];
        let base_name = &group_display_base[key];
        let is_multi_group = member_indices.len() >= 2;
        if is_multi_group {
            grouped_series_count += 1;
        }
        let member_names: Vec<String> = member_indices
            .iter()
            .map(|&i| raw_series[i].name.clone())
            .collect();
        let enabled_indices: Vec<usize> = member_indices
            .iter()
            .copied()
            .filter(|&i| raw_series[i].enabled)
            .collect();
        let group_enabled = !enabled_indices.is_empty();

        // Map to Y2 if base_name is in y2_names OR any enabled member (or all members when disabled) is in y2_names.
        let check_indices = if enabled_indices.is_empty() {
            member_indices.as_slice()
        } else {
            enabled_indices.as_slice()
        };
        let on_y2 = y2_names.contains(base_name)
            || check_indices
                .iter()
                .any(|&i| y2_names.contains(&raw_series[i].name));
        if on_y2 {
            effective_y2.push(base_name.clone());
        }

        // Collect condition buckets in order from enabled members (or all members if disabled so legend keeps bounds).
        let source_indices = if group_enabled {
            enabled_indices.as_slice()
        } else {
            member_indices.as_slice()
        };

        let mut bucket_keys: Vec<u64> = Vec::new();
        let mut buckets: HashMap<u64, Vec<&RawPoint>> = HashMap::new();
        for &s_idx in source_indices {
            for pt in &raw_series[s_idx].points {
                let bkey = if x_is_numeric {
                    if pt.x == 0.0 {
                        0u64
                    } else {
                        pt.x.to_bits()
                    }
                } else {
                    pt.col_index as u64
                };
                buckets
                    .entry(bkey)
                    .or_insert_with(|| {
                        bucket_keys.push(bkey);
                        Vec::new()
                    })
                    .push(pt);
            }
        }
        if x_is_numeric {
            bucket_keys.sort_by(|a, b| {
                let xa = buckets[a][0].x;
                let xb = buckets[b][0].x;
                xa.total_cmp(&xb)
            });
        } else {
            bucket_keys.sort_unstable();
        }

        let mut pts_json = Vec::with_capacity(bucket_keys.len());
        let mut pts_raw = Vec::with_capacity(bucket_keys.len());
        let mut pchip_xs = Vec::with_capacity(bucket_keys.len());
        let mut pchip_mean = Vec::with_capacity(bucket_keys.len());
        let mut pchip_low = Vec::with_capacity(bucket_keys.len());
        let mut pchip_high = Vec::with_capacity(bucket_keys.len());
        let mut max_n = 0usize;
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;

        for bkey in bucket_keys {
            let samples = &buckets[&bkey];
            let first = samples[0];
            let n = samples.len();
            max_n = max_n.max(n);
            let ys: Vec<f64> = samples.iter().map(|p| p.y).collect();
            let raw_ys: Vec<f64> = samples.iter().map(|p| p.raw_y).collect();
            let shares: Vec<f64> = samples.iter().map(|p| p.share_pct).collect();

            let mean_y = sum_slice(&ys) / (n as f64);
            let mean_raw_y = sum_slice(&raw_ys) / (n as f64);
            let mean_share = sum_slice(&shares) / (n as f64);

            let (sd, se, ci95) = if n >= 2 {
                let sq_diffs: Vec<f64> = ys.iter().map(|&v| (v - mean_y) * (v - mean_y)).collect();
                let var = (sum_slice(&sq_diffs) / ((n - 1) as f64)).max(0.0);
                let sd_v = var.sqrt();
                let se_v = sd_v / (n as f64).sqrt();
                let ci_v = student_t_95(n - 1) * se_v;
                (sd_v, se_v, ci_v)
            } else {
                (0.0, 0.0, 0.0)
            };

            let err = match replicate_mode {
                "sd" => sd,
                "se" => se,
                "ci95" => ci95,
                _ => 0.0,
            };
            let err_low = mean_y - err;
            let err_high = mean_y + err;
            min_y = min_y.min(err_low);
            max_y = max_y.max(err_high);

            let xv = if x_is_numeric {
                first.x
            } else {
                first.col_index as f64
            };
            pchip_xs.push(xv);
            pchip_mean.push(mean_y);
            pchip_low.push(err_low);
            pchip_high.push(err_high);

            pts_raw.push(RawPoint {
                col_index: first.col_index,
                x_label: first.x_label.clone(),
                x: first.x,
                y: mean_y,
                raw_y: mean_raw_y,
                share_pct: mean_share,
            });
            pts_json.push(json!({
                "col_index": first.col_index,
                "x_label": first.x_label,
                "x": first.x,
                "y": mean_y,
                "raw_y": mean_raw_y,
                "share_pct": mean_share,
                "n": n,
                "sd": sd,
                "se": se,
                "ci95": ci95,
                "err": err,
                "err_low": err_low,
                "err_high": err_high,
            }));
        }

        let smooth_points = if pchip_xs.len() >= 3 {
            pchip_eval(&pchip_xs, &pchip_mean, 56)
        } else {
            pchip_xs
                .iter()
                .copied()
                .zip(pchip_mean.iter().copied())
                .map(|(x, y)| [x, y])
                .collect()
        };
        let smooth_lower = if pchip_xs.len() >= 3 {
            pchip_eval(&pchip_xs, &pchip_low, 56)
        } else {
            pchip_xs
                .iter()
                .copied()
                .zip(pchip_low.iter().copied())
                .map(|(x, y)| [x, y])
                .collect()
        };
        let smooth_upper = if pchip_xs.len() >= 3 {
            pchip_eval(&pchip_xs, &pchip_high, 56)
        } else {
            pchip_xs
                .iter()
                .copied()
                .zip(pchip_high.iter().copied())
                .map(|(x, y)| [x, y])
                .collect()
        };

        let display_name = if is_multi_group && max_n >= 1 {
            format!("{base_name} (n={max_n})")
        } else {
            base_name.clone()
        };

        effective_raw.push(RawSeries {
            name: base_name.clone(),
            enabled: group_enabled,
            points: pts_raw,
        });

        effective_json.push(json!({
            "name": base_name,
            "display_name": display_name,
            "enabled": group_enabled,
            "is_replicate_group": is_multi_group,
            "max_n": max_n,
            "member_names": member_names,
            "min_y": if min_y.is_finite() { json!(min_y) } else { Value::Null },
            "max_y": if max_y.is_finite() { json!(max_y) } else { Value::Null },
            "points": pts_json,
            "smooth_points": smooth_points,
            "smooth_lower": smooth_lower,
            "smooth_upper": smooth_upper,
        }));
    }

    let note = if grouped_series_count == 0 && !raw_series.is_empty() {
        if tr {
            "Tekrarlı seri grubu algılanmadı (ör. P20-1, P20-2 veya aynı adlı satırlar)."
                .to_string()
        } else {
            "No replicate groups detected (e.g. P20-1, P20-2 or duplicate row names).".to_string()
        }
    } else {
        String::new()
    };

    let summary = json!({
        "active": true,
        "mode": replicate_mode,
        "grouped_count": grouped_series_count,
        "effective_y2_series": effective_y2,
        "note": note,
    });
    (effective_raw, effective_json, effective_y2, summary)
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:608-1450
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
// ============================================================================
// 2. Linear, Polynomial & Nonlinear Levenberg-Marquardt Curve Fitting
// ============================================================================

fn solve_linear_system<const N: usize>(mut a: [[f64; N]; N], mut b: [f64; N]) -> Option<[f64; N]> {
    for col in 0..N {
        let mut pivot_row = col;
        let mut max_abs = a[col][col].abs();
        for row in (col + 1)..N {
            let cand = a[row][col].abs();
            if cand > max_abs {
                max_abs = cand;
                pivot_row = row;
            }
        }
        if !max_abs.is_finite() || max_abs < 1e-14 {
            return None;
        }
        if pivot_row != col {
            a.swap(col, pivot_row);
            b.swap(col, pivot_row);
        }
        let piv = a[col][col];
        for row in (col + 1)..N {
            let factor = a[row][col] / piv;
            if factor == 0.0 {
                continue;
            }
            for k in col..N {
                a[row][k] -= factor * a[col][k];
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0; N];
    for row in (0..N).rev() {
        let mut sum = b[row];
        for k in (row + 1)..N {
            sum -= a[row][k] * x[k];
        }
        let diag = a[row][row];
        if !diag.is_finite() || diag.abs() < 1e-14 {
            return None;
        }
        x[row] = sum / diag;
        if !x[row].is_finite() {
            return None;
        }
    }
    Some(x)
}

fn r2_and_rmse(ys: &[f64], preds: &[f64]) -> (f64, f64) {
    let n = ys.len();
    if n == 0 || preds.len() != n {
        return (0.0, 0.0);
    }
    let mean_y = sum_slice(ys) / (n as f64);
    let res_sq: Vec<f64> = ys
        .iter()
        .zip(preds.iter())
        .map(|(&y, &yh)| {
            let e = y - yh;
            e * e
        })
        .collect();
    let tot_sq: Vec<f64> = ys
        .iter()
        .map(|&y| {
            let d = y - mean_y;
            d * d
        })
        .collect();
    let sse = sum_slice(&res_sq).max(0.0);
    let sst = sum_slice(&tot_sq).max(0.0);
    let r2 = if sst > 1e-28 {
        (1.0 - sse / sst).clamp(-99.0, 1.0)
    } else if sse <= 1e-24 {
        1.0
    } else {
        0.0
    };
    let rmse = (sse / (n as f64)).sqrt();
    (r2, rmse)
}

fn sample_fit_curve<F: Fn(f64) -> Option<f64>>(
    x_min: f64,
    x_max: f64,
    log_x: bool,
    eval: F,
) -> Vec<[f64; 2]> {
    let count = 96usize;
    if (x_max - x_min).abs() < 1e-12 {
        return eval(x_min).map(|y| vec![[x_min, y]]).unwrap_or_default();
    }
    let mut pts = Vec::with_capacity(count);
    let use_log_grid = log_x && x_min > 0.0 && x_max > x_min;
    let lx0 = if use_log_grid { x_min.ln() } else { 0.0 };
    let lx1 = if use_log_grid { x_max.ln() } else { 0.0 };

    for i in 0..count {
        let t = i as f64 / (count - 1) as f64;
        let xv = if use_log_grid {
            (lx0 + t * (lx1 - lx0)).exp()
        } else {
            x_min + t * (x_max - x_min)
        };
        if let Some(yv) = eval(xv).filter(|v| v.is_finite()) {
            pts.push([xv, yv]);
        }
    }
    pts
}

fn distinct_x_count(xs: &[f64]) -> usize {
    let mut sorted = xs.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    sorted.dedup_by(|a, b| (*a - *b).abs() <= 1e-11 * a.abs().max(b.abs()).max(1.0));
    sorted.len()
}

fn fit_linear_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    if distinct_x_count(xs) < 2 {
        return Err(if tr {
            "doğrusal uydurma için en az 2 farklı X noktası gerekir".into()
        } else {
            "linear fit requires at least 2 distinct X points".into()
        });
    }
    let n = xs.len() as f64;
    let mx = sum_slice(xs) / n;
    let my = sum_slice(ys) / n;
    let num_terms: Vec<f64> = xs
        .iter()
        .zip(ys.iter())
        .map(|(&x, &y)| (x - mx) * (y - my))
        .collect();
    let den_terms: Vec<f64> = xs.iter().map(|&x| (x - mx) * (x - mx)).collect();
    let sxx = sum_slice(&den_terms);
    if sxx <= 1e-28 {
        return Err("singular X".into());
    }
    let slope = sum_slice(&num_terms) / sxx;
    let intercept = my - slope * mx;
    let preds: Vec<f64> = xs.iter().map(|&x| slope * x + intercept).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points = sample_fit_curve(x_min, x_max, log_x, |x| Some(slope * x + intercept));

    let eq = if intercept.abs() < 1e-12 {
        format!("y = {}·x", format_num(slope))
    } else {
        format!("y = {}·x{}", format_num(slope), signed_term(intercept, ""))
    };
    Ok(json!({
        "model": "linear",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"a": slope, "b": intercept},
        "points": points,
    }))
}

fn fit_poly2_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    if distinct_x_count(xs) < 3 {
        return Err(if tr {
            "2. derece polinom için en az 3 farklı X noktası gerekir".into()
        } else {
            "quadratic fit requires at least 3 distinct X points".into()
        });
    }
    let n = xs.len() as f64;
    let mx = sum_slice(xs) / n;
    let span = xs
        .iter()
        .map(|&x| (x - mx).abs())
        .fold(0.0_f64, f64::max)
        .max(1e-9);

    let mut ata = [[0.0; 3]; 3];
    let mut atb = [0.0; 3];
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let u = (x - mx) / span;
        let basis = [1.0, u, u * u];
        for r in 0..3 {
            atb[r] += basis[r] * y;
            for c in 0..3 {
                ata[r][c] += basis[r] * basis[c];
            }
        }
    }
    let Some([c0, c1, c2]) = solve_linear_system(ata, atb) else {
        return Err("singular quadratic system".into());
    };
    // y = c0 + c1*(x - mx)/s + c2*(x - mx)^2/s^2 = a*x^2 + b*x + c
    let inv_s = 1.0 / span;
    let inv_s2 = inv_s * inv_s;
    let a = c2 * inv_s2;
    let b = c1 * inv_s - 2.0 * c2 * mx * inv_s2;
    let c = c0 - c1 * mx * inv_s + c2 * mx * mx * inv_s2;

    let eval = |x: f64| -> f64 {
        let u = (x - mx) / span;
        c0 + u * (c1 + u * c2)
    };
    let preds: Vec<f64> = xs.iter().map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points = sample_fit_curve(x_min, x_max, log_x, |x| Some(eval(x)));
    let eq = format!(
        "y = {}·x²{}{}",
        format_num(a),
        signed_term(b, "·x"),
        signed_term(c, "")
    );
    Ok(json!({
        "model": "poly2",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"a": a, "b": b, "c": c},
        "points": points,
    }))
}

fn fit_poly3_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    if distinct_x_count(xs) < 4 {
        return Err(if tr {
            "3. derece polinom için en az 4 farklı X noktası gerekir".into()
        } else {
            "cubic fit requires at least 4 distinct X points".into()
        });
    }
    let n = xs.len() as f64;
    let mx = sum_slice(xs) / n;
    let span = xs
        .iter()
        .map(|&x| (x - mx).abs())
        .fold(0.0_f64, f64::max)
        .max(1e-9);

    let mut ata = [[0.0; 4]; 4];
    let mut atb = [0.0; 4];
    for (&x, &y) in xs.iter().zip(ys.iter()) {
        let u = (x - mx) / span;
        let u2 = u * u;
        let basis = [1.0, u, u2, u2 * u];
        for r in 0..4 {
            atb[r] += basis[r] * y;
            for c in 0..4 {
                ata[r][c] += basis[r] * basis[c];
            }
        }
    }
    let Some([c0, c1, c2, c3]) = solve_linear_system(ata, atb) else {
        return Err("singular cubic system".into());
    };
    let inv_s = 1.0 / span;
    let inv_s2 = inv_s * inv_s;
    let inv_s3 = inv_s2 * inv_s;
    let a = c3 * inv_s3;
    let b = c2 * inv_s2 - 3.0 * c3 * mx * inv_s3;
    let c = c1 * inv_s - 2.0 * c2 * mx * inv_s2 + 3.0 * c3 * mx * mx * inv_s3;
    let d = c0 - c1 * mx * inv_s + c2 * mx * mx * inv_s2 - c3 * mx * mx * mx * inv_s3;

    let eval = |x: f64| -> f64 {
        let u = (x - mx) / span;
        c0 + u * (c1 + u * (c2 + u * c3))
    };
    let preds: Vec<f64> = xs.iter().map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points = sample_fit_curve(x_min, x_max, log_x, |x| Some(eval(x)));
    let eq = format!(
        "y = {}·x³{}{}{}",
        format_num(a),
        signed_term(b, "·x²"),
        signed_term(c, "·x"),
        signed_term(d, "")
    );
    Ok(json!({
        "model": "poly3",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"a": a, "b": b, "c": c, "d": d},
        "points": points,
    }))
}

/// Fit `y = alpha * exp(beta * u)` where `u = (x - x_min) / span` in `[0, 1]`,
/// initialized via y^2-weighted log-linear regression on positive points and refined on ALL
/// finite points (including y = 0!) via damped Levenberg-Marquardt.
fn solve_exp_normalized(us: &[f64], ys: &[f64]) -> Option<(f64, f64)> {
    // Weighted log-linear initialization on strictly positive points.
    let pos: Vec<(f64, f64)> = us
        .iter()
        .copied()
        .zip(ys.iter().copied())
        .filter(|&(_, y)| y > 0.0)
        .collect();
    if pos.len() < 2 {
        return None;
    }
    let mut sw = 0.0;
    let mut swu = 0.0;
    let mut swz = 0.0;
    for &(u, y) in &pos {
        let w = (y * y).max(1e-18);
        sw += w;
        swu += w * u;
        swz += w * y.ln();
    }
    let mu = swu / sw;
    let mz = swz / sw;
    let mut num = 0.0;
    let mut den = 0.0;
    for &(u, y) in &pos {
        let w = (y * y).max(1e-18);
        num += w * (u - mu) * (y.ln() - mz);
        den += w * (u - mu) * (u - mu);
    }
    if den <= 1e-24 {
        return None;
    }
    let mut beta = (num / den).clamp(-35.0, 35.0);
    let mut alpha = (mz - beta * mu).exp();
    if !alpha.is_finite() || alpha <= 0.0 {
        alpha = ys.iter().copied().fold(0.0_f64, f64::max).max(1e-9);
    }

    // Damped Levenberg-Marquardt on ALL points (including y == 0).
    let sse_at = |a: f64, b: f64| -> f64 {
        us.iter()
            .zip(ys.iter())
            .map(|(&u, &y)| {
                let pred = a * (b * u).clamp(-60.0, 60.0).exp();
                let r = y - pred;
                r * r
            })
            .sum()
    };

    let mut cur_sse = sse_at(alpha, beta);
    let mut lambda = 1e-3_f64;
    for _ in 0..60 {
        let mut jtj = [[0.0; 2]; 2];
        let mut jtr = [0.0; 2];
        for (&u, &y) in us.iter().zip(ys.iter()) {
            let eu = (beta * u).clamp(-60.0, 60.0).exp();
            let pred = alpha * eu;
            let r = y - pred;
            let j0 = eu;
            let j1 = alpha * u * eu;
            jtj[0][0] += j0 * j0;
            jtj[0][1] += j0 * j1;
            jtj[1][0] += j1 * j0;
            jtj[1][1] += j1 * j1;
            jtr[0] += j0 * r;
            jtr[1] += j1 * r;
        }
        let damped = [
            [jtj[0][0] + lambda * (jtj[0][0].max(1e-9)), jtj[0][1]],
            [jtj[1][0], jtj[1][1] + lambda * (jtj[1][1].max(1e-9))],
        ];
        let Some([da, db]) = solve_linear_system(damped, jtr) else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        };
        let cand_a = (alpha + da).max(1e-30);
        let cand_b = (beta + db).clamp(-40.0, 40.0);
        let cand_sse = sse_at(cand_a, cand_b);
        if cand_sse.is_finite() && cand_sse < cur_sse {
            let rel_improve = (cur_sse - cand_sse) / cur_sse.max(1e-24);
            alpha = cand_a;
            beta = cand_b;
            cur_sse = cand_sse;
            lambda = (lambda * 0.35).max(1e-9);
            if rel_improve < 1e-11 && da.abs() <= 1e-9 * alpha.max(1.0) && db.abs() <= 1e-9 {
                break;
            }
        } else {
            lambda *= 4.0;
            if lambda > 1e8 {
                break;
            }
        }
    }
    Some((alpha, beta))
}

fn fit_exponential_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    if distinct_x_count(xs) < 2 {
        return Err(if tr {
            "üstel uydurma için en az 2 farklı X noktası gerekir".into()
        } else {
            "exponential fit requires at least 2 distinct X points".into()
        });
    }
    let pos_count = ys.iter().filter(|&&y| y > 0.0).count();
    if pos_count < 2 {
        return Err(if tr {
            "üstel uydurma için en az 2 pozitif Y ölçümü gerekir".into()
        } else {
            "exponential fit requires at least 2 positive Y values".into()
        });
    }
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let span = (x_max - x_min).max(1e-12);
    let us: Vec<f64> = xs.iter().map(|&x| (x - x_min) / span).collect();

    let Some((alpha, beta)) = solve_exp_normalized(&us, ys) else {
        return Err(if tr {
            "üstel model yakınsamadı".into()
        } else {
            "exponential model did not converge".into()
        });
    };

    let b = beta / span;
    let eval = |x: f64| -> f64 { alpha * (beta * (x - x_min) / span).clamp(-80.0, 80.0).exp() };
    let preds: Vec<f64> = xs.iter().map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let points = sample_fit_curve(x_min, x_max, log_x, |x| Some(eval(x)));

    let shift_exp = -b * x_min;
    let (eq, a_report) = if shift_exp.abs() <= 60.0 {
        let a = alpha * shift_exp.exp();
        let sign_b = if b >= 0.0 { "" } else { "−" };
        (
            format!(
                "y = {}·e^({sign_b}{}·x)",
                format_num(a),
                format_num(b.abs())
            ),
            a,
        )
    } else {
        let sign_b = if b >= 0.0 { "" } else { "−" };
        (
            format!(
                "y = {}·e^({sign_b}{}·(x−{}))",
                format_num(alpha),
                format_num(b.abs()),
                format_num(x_min)
            ),
            alpha,
        )
    };

    Ok(json!({
        "model": "exp",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"a": a_report, "b": b, "y_at_xmin": alpha, "x_min": x_min},
        "points": points,
    }))
}

fn fit_power_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    let valid_pairs: Vec<(f64, f64)> = xs
        .iter()
        .copied()
        .zip(ys.iter().copied())
        .filter(|&(x, _)| x > 0.0)
        .collect();
    let vx: Vec<f64> = valid_pairs.iter().map(|p| p.0).collect();
    let vy: Vec<f64> = valid_pairs.iter().map(|p| p.1).collect();
    if distinct_x_count(&vx) < 2 || vy.iter().filter(|&&y| y > 0.0).count() < 2 {
        return Err(if tr {
            "güç yasası için X > 0 ve en az 2 pozitif Y noktası gerekir".into()
        } else {
            "power-law fit requires X > 0 and at least 2 positive Y values".into()
        });
    }
    let x_min = vx.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = vx.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let lx0 = x_min.ln();
    let lspan = (x_max.ln() - lx0).max(1e-12);
    let us: Vec<f64> = vx.iter().map(|&x| (x.ln() - lx0) / lspan).collect();

    let Some((alpha, beta)) = solve_exp_normalized(&us, &vy) else {
        return Err(if tr {
            "güç yasası yakınsamadı".into()
        } else {
            "power-law fit did not converge".into()
        });
    };
    let b = beta / lspan;
    let a = alpha * (-b * lx0).clamp(-80.0, 80.0).exp();
    let eval = |x: f64| -> Option<f64> {
        if x <= 0.0 {
            None
        } else {
            Some(alpha * (beta * (x.ln() - lx0) / lspan).clamp(-80.0, 80.0).exp())
        }
    };
    let preds: Vec<f64> = vx.iter().filter_map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(&vy, &preds);
    let points = sample_fit_curve(x_min, x_max, log_x, eval);
    let sign_b = if b >= 0.0 { "" } else { "−" };
    let eq = format!("y = {}·x^({sign_b}{})", format_num(a), format_num(b.abs()));

    Ok(json!({
        "model": "power",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"a": a, "b": b},
        "points": points,
    }))
}

pub(super) fn fit_arrhenius_series(
    units: &dyn crate::units::UnitResolver,
    xs: &[f64],
    ys: &[f64],
    x_unit: &str,
    log_x: bool,
    tr: bool,
) -> Result<Value, String> {
    // The shared catalog owns the temperature affine map (K = slope * x + offset);
    // incompatible units are rejected instead of being read as K.
    let (slope_k, offset_k) = units
        .temperature_affine(x_unit)
        .map(|a| (a.scale(), a.offset()))
        .map_err(|message| {
            if tr {
                format!(
                    "Arrhenius uydurma için X birimi geçerli bir sıcaklık birimi olmalı: {message}"
                )
            } else {
                format!("Arrhenius fit needs a valid temperature X unit: {message}")
            }
        })?;
    let is_celsius = offset_k != 0.0;

    let valid: Vec<(f64, f64, f64)> = xs
        .iter()
        .copied()
        .zip(ys.iter().copied())
        .filter_map(|(x, y)| {
            let tk = slope_k * x + offset_k;
            (tk > 0.0).then_some((x, tk, y))
        })
        .collect();
    let vx: Vec<f64> = valid.iter().map(|p| p.0).collect();
    let vtk: Vec<f64> = valid.iter().map(|p| p.1).collect();
    let vy: Vec<f64> = valid.iter().map(|p| p.2).collect();

    if distinct_x_count(&vtk) < 2 || vy.iter().filter(|&&y| y > 0.0).count() < 2 {
        return Err(if tr {
            "Arrhenius uydurma için T(K) > 0 ve en az 2 pozitif Y ölçümü gerekir".into()
        } else {
            "Arrhenius fit requires T(K) > 0 and at least 2 positive Y values".into()
        });
    }

    let inv_t: Vec<f64> = vtk.iter().map(|&tk| 1.0 / tk).collect();
    let inv_min = inv_t.iter().copied().fold(f64::INFINITY, f64::min);
    let inv_max = inv_t.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let inv_span = (inv_max - inv_min).max(1e-15);
    let us: Vec<f64> = inv_t.iter().map(|&it| (it - inv_min) / inv_span).collect();

    let Some((alpha, beta)) = solve_exp_normalized(&us, &vy) else {
        return Err(if tr {
            "Arrhenius modeli yakınsamadı".into()
        } else {
            "Arrhenius model did not converge".into()
        });
    };

    // y = alpha * exp(beta * (1/T - inv_min) / inv_span) = A * exp(slope_inv_t / T)
    // Standard Arrhenius: y = A * exp(-Ea / (R * T))  =>  Ea = -slope_inv_t * R  [kJ/mol]
    let slope_inv_t = beta / inv_span;
    let ea_kj_mol = -slope_inv_t * GAS_CONSTANT_KJ_MOL_K;
    let shift = -slope_inv_t * inv_min;
    let pre_factor = alpha * shift.clamp(-80.0, 80.0).exp();

    let eval = |x: f64| -> Option<f64> {
        let tk = slope_k * x + offset_k;
        if tk <= 0.0 {
            None
        } else {
            let u = (1.0 / tk - inv_min) / inv_span;
            Some(alpha * (beta * u).clamp(-80.0, 80.0).exp())
        }
    };
    let preds: Vec<f64> = vx.iter().filter_map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(&vy, &preds);
    let x_min = vx.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = vx.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points = sample_fit_curve(x_min, x_max, log_x, eval);

    let eq = if ea_kj_mol >= 0.0 {
        format!(
            "y = {}·exp(−{} kJ/mol / RT)",
            format_num(pre_factor),
            format_num(ea_kj_mol)
        )
    } else {
        format!(
            "y = {}·exp(+{} kJ/mol / RT)",
            format_num(pre_factor),
            format_num(ea_kj_mol.abs())
        )
    };

    Ok(json!({
        "model": "arrhenius",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {
            "A": pre_factor,
            "Ea_kJ_mol": ea_kj_mol,
            "slope_1_over_T": slope_inv_t,
            "celsius_converted": is_celsius,
        },
        "points": points,
    }))
}

fn fit_boltzmann_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    if distinct_x_count(xs) < 4 {
        return Err(if tr {
            "Boltzmann sigmoid uydurma için en az 4 farklı X noktası gerekir".into()
        } else {
            "Boltzmann sigmoid fit requires at least 4 distinct X points".into()
        });
    }
    let mut pairs: Vec<(f64, f64)> = xs.iter().copied().zip(ys.iter().copied()).collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));

    let x_min = pairs.first().unwrap().0;
    let x_max = pairs.last().unwrap().0;
    let span = (x_max - x_min).max(1e-9);
    let y_first = pairs.first().unwrap().1;
    let y_last = pairs.last().unwrap().1;

    // Estimate inflection center x0 from steepest finite-difference slope.
    let mut x0_init = 0.5 * (x_min + x_max);
    let mut max_grad = -1.0_f64;
    for w in pairs.windows(2) {
        let dx = (w[1].0 - w[0].0).abs();
        if dx > 1e-12 {
            let g = ((w[1].1 - w[0].1) / dx).abs();
            if g > max_grad {
                max_grad = g;
                x0_init = 0.5 * (w[0].0 + w[1].0);
            }
        }
    }

    // Model: y = a2 + (a1 - a2) / (1 + exp((x - x0) / dx))
    let mut a1 = y_first;
    let mut a2 = y_last;
    if (a1 - a2).abs() < 1e-9 {
        let y_lo = ys.iter().copied().fold(f64::INFINITY, f64::min);
        let y_hi = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        a1 = y_hi;
        a2 = y_lo;
    }
    let mut x0 = x0_init;
    let mut width = (span / 6.0).max(1e-6);

    let sse_at = |p: [f64; 4]| -> f64 {
        let [p_a1, p_a2, p_x0, p_dx] = p;
        xs.iter()
            .zip(ys.iter())
            .map(|(&x, &y)| {
                let z = ((x - p_x0) / p_dx).clamp(-50.0, 50.0);
                let yh = p_a2 + (p_a1 - p_a2) / (1.0 + z.exp());
                let r = y - yh;
                r * r
            })
            .sum()
    };

    let mut cur_p = [a1, a2, x0, width];
    let mut cur_sse = sse_at(cur_p);
    let mut lambda = 1e-2_f64;

    for _ in 0..70 {
        let [pa1, pa2, px0, pdx] = cur_p;
        let mut jtj = [[0.0; 4]; 4];
        let mut jtr = [0.0; 4];
        for (&x, &y) in xs.iter().zip(ys.iter()) {
            let z = ((x - px0) / pdx).clamp(-45.0, 45.0);
            let ez = z.exp();
            let denom = 1.0 + ez;
            let inv_d = 1.0 / denom;
            let inv_d2 = inv_d * inv_d;
            let yh = pa2 + (pa1 - pa2) * inv_d;
            let r = y - yh;

            let j0 = inv_d;
            let j1 = 1.0 - inv_d;
            let common = (pa1 - pa2) * ez * inv_d2;
            let j2 = common / pdx;
            let j3 = common * (x - px0) / (pdx * pdx);
            let jac = [j0, j1, j2, j3];
            for r_i in 0..4 {
                jtr[r_i] += jac[r_i] * r;
                for c_i in 0..4 {
                    jtj[r_i][c_i] += jac[r_i] * jac[c_i];
                }
            }
        }
        let mut damped = jtj;
        for d_i in 0..4 {
            damped[d_i][d_i] += lambda * jtj[d_i][d_i].max(1e-9);
        }
        let Some(dp) = solve_linear_system(damped, jtr) else {
            lambda *= 10.0;
            if lambda > 1e8 {
                break;
            }
            continue;
        };
        let mut cand_dx = cur_p[3] + dp[3];
        if cand_dx.abs() < span * 1e-4 {
            cand_dx = (span * 1e-4).copysign(if cand_dx == 0.0 { 1.0 } else { cand_dx });
        }
        let cand_p = [
            cur_p[0] + dp[0],
            cur_p[1] + dp[1],
            (cur_p[2] + dp[2]).clamp(x_min - span, x_max + span),
            cand_dx,
        ];
        let cand_sse = sse_at(cand_p);
        if cand_sse.is_finite() && cand_sse < cur_sse {
            let rel = (cur_sse - cand_sse) / cur_sse.max(1e-24);
            cur_p = cand_p;
            cur_sse = cand_sse;
            lambda = (lambda * 0.4).max(1e-9);
            if rel < 1e-10 {
                break;
            }
        } else {
            lambda *= 4.0;
            if lambda > 1e8 {
                break;
            }
        }
    }

    [a1, a2, x0, width] = cur_p;
    let eval = |x: f64| -> Option<f64> {
        let z = ((x - x0) / width).clamp(-60.0, 60.0);
        Some(a2 + (a1 - a2) / (1.0 + z.exp()))
    };
    let preds: Vec<f64> = xs.iter().filter_map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let points = sample_fit_curve(x_min, x_max, log_x, eval);
    let eq = format!(
        "y = {}{} / (1 + e^((x{})/{}))",
        format_num(a2),
        signed_term(a1 - a2, ""),
        signed_term(-x0, ""),
        format_num(width)
    );
    Ok(json!({
        "model": "boltzmann",
        "equation": eq,
        "r2": r2,
        "rmse": rmse,
        "params": {"A1": a1, "A2": a2, "x0": x0, "dx": width},
        "points": points,
    }))
}

pub(super) fn compute_series_fits(
    units: &dyn crate::units::UnitResolver,
    series_list: &[RawSeries],
    fit_mode: &str,
    x_is_numeric: bool,
    x_unit: &str,
    log_x: bool,
    tr: bool,
) -> (Vec<Value>, Vec<String>) {
    let mut fits = Vec::new();
    let mut skipped_by_reason: Vec<(String, Vec<String>)> = Vec::new();

    for (orig_idx, s) in series_list.iter().enumerate() {
        if !s.enabled || s.points.is_empty() {
            continue;
        }
        let mut xs = Vec::with_capacity(s.points.len());
        let mut ys = Vec::with_capacity(s.points.len());
        for pt in &s.points {
            let xv = if x_is_numeric {
                pt.x
            } else {
                pt.col_index as f64
            };
            if log_x && x_is_numeric && xv <= 0.0 {
                continue;
            }
            if xv.is_finite() && pt.y.is_finite() {
                xs.push(xv);
                ys.push(pt.y);
            }
        }

        let res = match fit_mode {
            "linear" => fit_linear_series(&xs, &ys, log_x && x_is_numeric, tr),
            "poly2" => fit_poly2_series(&xs, &ys, log_x && x_is_numeric, tr),
            "poly3" => fit_poly3_series(&xs, &ys, log_x && x_is_numeric, tr),
            "exp" => fit_exponential_series(&xs, &ys, log_x && x_is_numeric, tr),
            "power" => fit_power_series(&xs, &ys, log_x && x_is_numeric, tr),
            "arrhenius" => fit_arrhenius_series(units, &xs, &ys, x_unit, log_x && x_is_numeric, tr),
            "boltzmann" => fit_boltzmann_series(&xs, &ys, log_x && x_is_numeric, tr),
            _ => continue,
        };

        match res {
            Ok(mut val) => {
                val["series_index"] = json!(orig_idx);
                val["series_name"] = json!(s.name);
                fits.push(val);
            }
            Err(reason) => {
                if let Some(entry) = skipped_by_reason.iter_mut().find(|(r, _)| r == &reason) {
                    entry.1.push(s.name.clone());
                } else {
                    skipped_by_reason.push((reason, vec![s.name.clone()]));
                }
            }
        }
    }

    let notes = skipped_by_reason
        .into_iter()
        .map(|(reason, names)| format!("{}: {reason}.", names.join(", ")))
        .collect();
    (fits, notes)
}

// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:1451-2289
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
// ============================================================================
// 3. Monotone-Clamped Catmull-Rom 2D Field + Marching Squares Iso-Contour
// ============================================================================

fn catmull_rom_clamped(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    let raw = 0.5
        * ((2.0 * p1)
            + (-p0 + p2) * t
            + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
            + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3);
    let lo = p1.min(p2);
    let hi = p1.max(p2);
    raw.clamp(lo, hi)
}

fn fill_missing_matrix(
    raw: &[Vec<Option<f64>>],
    rows: usize,
    cols: usize,
) -> Option<Vec<Vec<f64>>> {
    let mut finite_vals = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            if let Some(v) = raw.get(r).and_then(|row| row.get(c)).copied().flatten() {
                if v.is_finite() {
                    finite_vals.push(v);
                }
            }
        }
    }
    if finite_vals.is_empty() {
        return None;
    }
    let fallback = sum_slice(&finite_vals) / (finite_vals.len() as f64);
    let mut filled = vec![vec![fallback; cols]; rows];

    for r in 0..rows {
        for c in 0..cols {
            if let Some(v) = raw.get(r).and_then(|row| row.get(c)).copied().flatten() {
                if v.is_finite() {
                    filled[r][c] = v;
                    continue;
                }
            }
            // Nearest inverse-distance neighbor fill for sparse missing cells.
            let mut w_sum = 0.0;
            let mut v_sum = 0.0;
            for rr in 0..rows {
                for cc in 0..cols {
                    if let Some(nv) = raw.get(rr).and_then(|row| row.get(cc)).copied().flatten() {
                        if nv.is_finite() {
                            let d2 = ((rr as isize - r as isize).pow(2)
                                + (cc as isize - c as isize).pow(2))
                                as f64;
                            let w = 1.0 / d2.max(1.0);
                            w_sum += w;
                            v_sum += w * nv;
                        }
                    }
                }
            }
            filled[r][c] = if w_sum > 0.0 { v_sum / w_sum } else { fallback };
        }
    }
    Some(filled)
}

fn sample_bicubic_clamped(matrix: &[Vec<f64>], u: f64, v: f64) -> f64 {
    let rows = matrix.len();
    let cols = matrix[0].len();
    let fx = (u.clamp(0.0, 1.0)) * ((cols - 1) as f64);
    let fy = (v.clamp(0.0, 1.0)) * ((rows - 1) as f64);

    let ix = (fx.floor() as isize).clamp(0, (cols as isize) - 2);
    let iy = (fy.floor() as isize).clamp(0, (rows as isize) - 2);
    let tx = (fx - (ix as f64)).clamp(0.0, 1.0);
    let ty = (fy - (iy as f64)).clamp(0.0, 1.0);

    let get = |r: isize, c: isize| -> f64 {
        let rc = r.clamp(0, (rows as isize) - 1) as usize;
        let cc = c.clamp(0, (cols as isize) - 1) as usize;
        matrix[rc][cc]
    };

    let mut col_interp = [0.0; 4];
    for (k, r_off) in (-1..=2).enumerate() {
        let r = iy + r_off;
        col_interp[k] = catmull_rom_clamped(
            get(r, ix - 1),
            get(r, ix),
            get(r, ix + 1),
            get(r, ix + 2),
            tx,
        );
    }
    catmull_rom_clamped(
        col_interp[0],
        col_interp[1],
        col_interp[2],
        col_interp[3],
        ty,
    )
}

fn parse_heatmap_grid(
    request: &Value,
) -> Option<(
    Vec<String>,
    Vec<String>,
    Vec<Vec<Option<f64>>>,
    Vec<Vec<Option<f64>>>,
)> {
    let hm = request.get("heatmap")?;
    let row_labels: Vec<String> = hm["row_labels"]
        .as_array()?
        .iter()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect();
    let col_labels: Vec<String> = hm["col_labels"]
        .as_array()?
        .iter()
        .map(|v| v.as_str().unwrap_or("").to_string())
        .collect();
    let parse_cells = |val: &Value| -> Vec<Vec<Option<f64>>> {
        val.as_array()
            .map(|rows| {
                rows.iter()
                    .map(|r| {
                        r.as_array()
                            .map(|cols| {
                                cols.iter()
                                    .map(|c| c.as_f64().filter(|f| f.is_finite()))
                                    .collect()
                            })
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let cells = parse_cells(&hm["cells"]);
    let raw_cells = if hm.get("raw_cells").is_some() {
        parse_cells(&hm["raw_cells"])
    } else {
        cells.clone()
    };
    Some((row_labels, col_labels, cells, raw_cells))
}

fn stitch_segments(segments: Vec<([f64; 2], [f64; 2])>) -> Vec<Vec<[f64; 2]>> {
    if segments.is_empty() {
        return Vec::new();
    }
    let eps2 = 1e-9_f64;
    let dist2 = |a: [f64; 2], b: [f64; 2]| -> f64 {
        let dx = a[0] - b[0];
        let dy = a[1] - b[1];
        dx * dx + dy * dy
    };

    let mut used = vec![false; segments.len()];
    let mut polylines = Vec::new();

    for start_idx in 0..segments.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (p0, p1) = segments[start_idx];
        let mut chain = vec![p0, p1];

        // Extend forward and backward greedily.
        loop {
            let mut extended = false;
            let head = chain[0];
            let tail = *chain.last().unwrap();
            for i in 0..segments.len() {
                if used[i] {
                    continue;
                }
                let (a, b) = segments[i];
                if dist2(tail, a) <= eps2 {
                    chain.push(b);
                    used[i] = true;
                    extended = true;
                    break;
                } else if dist2(tail, b) <= eps2 {
                    chain.push(a);
                    used[i] = true;
                    extended = true;
                    break;
                } else if dist2(head, b) <= eps2 {
                    chain.insert(0, a);
                    used[i] = true;
                    extended = true;
                    break;
                } else if dist2(head, a) <= eps2 {
                    chain.insert(0, b);
                    used[i] = true;
                    extended = true;
                    break;
                }
            }
            if !extended {
                break;
            }
        }
        polylines.push(chain);
    }
    polylines
}

fn marching_squares_level(
    field: &[Vec<f64>],
    nx: usize,
    ny: usize,
    threshold: f64,
) -> Vec<Vec<[f64; 2]>> {
    let mut segments: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let inv_nx = 1.0 / ((nx - 1) as f64);
    let inv_ny = 1.0 / ((ny - 1) as f64);

    let interp = |v0: f64, v1: f64| -> f64 {
        let dv = v1 - v0;
        if dv.abs() < 1e-15 {
            0.5
        } else {
            ((threshold - v0) / dv).clamp(0.0, 1.0)
        }
    };

    for r in 0..(ny - 1) {
        let v_top = (r as f64) * inv_ny;
        let v_bot = ((r + 1) as f64) * inv_ny;
        for c in 0..(nx - 1) {
            let u_left = (c as f64) * inv_nx;
            let u_right = ((c + 1) as f64) * inv_nx;

            // Corner values: tl (bit 3), tr (bit 2), br (bit 1), bl (bit 0)
            let tl = field[r][c];
            let tr = field[r][c + 1];
            let br = field[r + 1][c + 1];
            let bl = field[r + 1][c];

            let mut mask = 0u8;
            if tl >= threshold {
                mask |= 8;
            }
            if tr >= threshold {
                mask |= 4;
            }
            if br >= threshold {
                mask |= 2;
            }
            if bl >= threshold {
                mask |= 1;
            }
            if mask == 0 || mask == 15 {
                continue;
            }

            let top_pt = [u_left + interp(tl, tr) * inv_nx, v_top];
            let right_pt = [u_right, v_top + interp(tr, br) * inv_ny];
            let bot_pt = [u_left + interp(bl, br) * inv_nx, v_bot];
            let left_pt = [u_left, v_top + interp(tl, bl) * inv_ny];
            let center = 0.25 * (tl + tr + br + bl);

            match mask {
                1 | 14 => segments.push((left_pt, bot_pt)),
                2 | 13 => segments.push((bot_pt, right_pt)),
                3 | 12 => segments.push((left_pt, right_pt)),
                4 | 11 => segments.push((top_pt, right_pt)),
                6 | 9 => segments.push((top_pt, bot_pt)),
                7 | 8 => segments.push((left_pt, top_pt)),
                5 => {
                    if center >= threshold {
                        segments.push((left_pt, top_pt));
                        segments.push((bot_pt, right_pt));
                    } else {
                        segments.push((left_pt, bot_pt));
                        segments.push((top_pt, right_pt));
                    }
                }
                10 => {
                    if center >= threshold {
                        segments.push((left_pt, bot_pt));
                        segments.push((top_pt, right_pt));
                    } else {
                        segments.push((left_pt, top_pt));
                        segments.push((bot_pt, right_pt));
                    }
                }
                _ => {}
            }
        }
    }

    stitch_segments(segments)
}

pub(super) fn compute_contour_scene(request: &Value, tr: bool) -> Value {
    let Some((row_labels, col_labels, raw_opt, _)) = parse_heatmap_grid(request) else {
        return json!({"valid": false, "note": if tr { "Kontur verisi bulunamadı." } else { "No contour matrix available." }});
    };
    let rows = row_labels.len();
    let cols = col_labels.len();
    if rows < 2 || cols < 2 {
        return json!({
            "valid": false,
            "note": if tr {
                "Eş-değer kontur haritası için en az 2×2 boyutunda sayısal matris gerekir."
            } else {
                "Filled iso-contour requires at least a 2×2 numeric matrix."
            }
        });
    }
    let Some(matrix) = fill_missing_matrix(&raw_opt, rows, cols) else {
        return json!({"valid": false, "note": if tr { "Sayısal hücre bulunamadı." } else { "No numeric cells found." }});
    };

    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let mut min_pos = f64::INFINITY;
    for r in &matrix {
        for &v in r {
            v_min = v_min.min(v);
            v_max = v_max.max(v);
            if v > 0.0 {
                min_pos = min_pos.min(v);
            }
        }
    }
    if !v_min.is_finite() || !v_max.is_finite() {
        return json!({"valid": false, "note": ""});
    }

    let log_y = request["log_y"].as_bool().unwrap_or(false);
    let use_log = log_y && v_max > 0.0 && min_pos.is_finite() && v_max > min_pos;
    let floor_pos = if use_log { min_pos * 0.5 } else { 1.0 };

    let transformed_matrix: Vec<Vec<f64>> = matrix
        .iter()
        .map(|row| {
            row.iter()
                .map(|&v| if use_log { v.max(floor_pos).log10() } else { v })
                .collect()
        })
        .collect();

    let t_min = if use_log { floor_pos.log10() } else { v_min };
    let t_max = if use_log { v_max.log10() } else { v_max };
    let t_span = (t_max - t_min).max(1e-12);

    let levels_count = request["contour_levels"]
        .as_u64()
        .unwrap_or(10)
        .clamp(4, 24) as usize;

    let nx = 56usize;
    let ny = 44usize;
    let mut field = vec![vec![0.0; nx]; ny];
    let mut band_indices = Vec::with_capacity(nx * ny);

    for r in 0..ny {
        let v = r as f64 / ((ny - 1) as f64);
        for c in 0..nx {
            let u = c as f64 / ((nx - 1) as f64);
            let tv = sample_bicubic_clamped(&transformed_matrix, u, v);
            field[r][c] = tv;
            let norm = ((tv - t_min) / t_span).clamp(0.0, 1.0);
            let band = ((norm * (levels_count as f64)).floor() as usize).min(levels_count - 1);
            band_indices.push(band as u8);
        }
    }

    let mut band_edges = Vec::with_capacity(levels_count + 1);
    for k in 0..=levels_count {
        let tv = t_min + (k as f64 / levels_count as f64) * t_span;
        let dv = if use_log { 10_f64.powf(tv) } else { tv };
        band_edges.push(dv);
    }

    let mut contour_lines = Vec::new();
    if (v_max - v_min).abs() > 1e-12 {
        for k in 1..levels_count {
            let tv = t_min + (k as f64 / levels_count as f64) * t_span;
            let dv = if use_log { 10_f64.powf(tv) } else { tv };
            let polylines = marching_squares_level(&field, nx, ny, tv);
            if polylines.is_empty() {
                continue;
            }
            // Pick midpoint of the longest interior polyline for optional contour value label.
            let label_anchor = polylines
                .iter()
                .filter(|pl| pl.len() >= 5)
                .max_by_key(|pl| pl.len())
                .and_then(|pl| {
                    let mid = pl.len() / 2;
                    let pt = pl[mid];
                    (pt[0] > 0.08 && pt[0] < 0.92 && pt[1] > 0.08 && pt[1] < 0.92).then_some(pt)
                });
            contour_lines.push(json!({
                "level_index": k,
                "norm": k as f64 / levels_count as f64,
                "value": dv,
                "label": format_num(dv),
                "is_major": k % 2 == 0 || levels_count <= 6,
                "label_anchor": label_anchor,
                "polylines": polylines,
            }));
        }
    }

    json!({
        "valid": true,
        "nx": nx,
        "ny": ny,
        "levels_count": levels_count,
        "use_log": use_log,
        "v_min": v_min,
        "v_max": v_max,
        "band_edges": band_edges,
        "band_indices": band_indices,
        "lines": contour_lines,
        "row_labels": row_labels,
        "col_labels": col_labels,
        "knot_values": matrix,
    })
}

// ============================================================================
// 4. Shaded 3D Surface Mesh with Back-Wall Culling & Depth Sorting
// ============================================================================

fn project_3d(
    x: f64,
    y: f64,
    z: f64,
    cos_yaw: f64,
    sin_yaw: f64,
    cos_pitch: f64,
    sin_pitch: f64,
) -> ([f64; 2], f64) {
    let x1 = x * cos_yaw - y * sin_yaw;
    let y1 = x * sin_yaw + y * cos_yaw;
    let sx = x1;
    let sy = -z * cos_pitch - y1 * sin_pitch;
    // Viewer looks from negative y1 towards positive y1, and from above (+z).
    // Larger `y1 * cos_pitch - z * sin_pitch` is further away from the camera!
    let depth = y1 * cos_pitch - z * sin_pitch;
    ([sx, sy], depth)
}

pub(super) fn compute_surface_3d_scene(request: &Value, tr: bool) -> Value {
    let Some((row_labels, col_labels, raw_opt, raw_orig_opt)) = parse_heatmap_grid(request) else {
        return json!({"valid": false, "note": if tr { "3B yüzey verisi bulunamadı." } else { "No 3D surface matrix available." }});
    };
    let rows = row_labels.len();
    let cols = col_labels.len();
    if rows < 2 || cols < 2 {
        return json!({
            "valid": false,
            "note": if tr {
                "Gölgeli 3B yüzey için en az 2×2 boyutunda sayısal matris gerekir."
            } else {
                "Shaded 3D surface requires at least a 2×2 numeric matrix."
            }
        });
    }
    let Some(matrix) = fill_missing_matrix(&raw_opt, rows, cols) else {
        return json!({"valid": false, "note": if tr { "Sayısal hücre bulunamadı." } else { "No numeric cells found." }});
    };

    let reverse_x = request["reverse_x"].as_bool().unwrap_or(false);
    let reverse_y = request["reverse_y"].as_bool().unwrap_or(false);
    let log_y = request["log_y"].as_bool().unwrap_or(false);

    let mut v_min = f64::INFINITY;
    let mut v_max = f64::NEG_INFINITY;
    let mut min_pos = f64::INFINITY;
    for r in &matrix {
        for &v in r {
            v_min = v_min.min(v);
            v_max = v_max.max(v);
            if v > 0.0 {
                min_pos = min_pos.min(v);
            }
        }
    }
    let use_log = log_y && v_max > 0.0 && min_pos.is_finite() && v_max > min_pos;
    let floor_pos = if use_log { min_pos * 0.5 } else { 1.0 };
    let t_min = if use_log { floor_pos.log10() } else { v_min };
    let t_max = if use_log { v_max.log10() } else { v_max };
    let t_span = (t_max - t_min).max(1e-12);

    let transformed_matrix: Vec<Vec<f64>> = matrix
        .iter()
        .map(|row| {
            row.iter()
                .map(|&v| if use_log { v.max(floor_pos).log10() } else { v })
                .collect()
        })
        .collect();

    let cam = request
        .get("surface_camera")
        .and_then(|v| serde_json::from_value::<[f64; 2]>(v.clone()).ok())
        .unwrap_or([-38.0, 28.0]);
    let yaw_deg = if cam[0].is_finite() { cam[0] } else { -38.0 };
    let pitch_deg = if cam[1].is_finite() {
        cam[1].clamp(8.0, 82.0)
    } else {
        28.0
    };
    let yaw = yaw_deg.to_radians();
    let pitch = pitch_deg.to_radians();
    let (cos_yaw, sin_yaw) = (yaw.cos(), yaw.sin());
    let (cos_pitch, sin_pitch) = (pitch.cos(), pitch.sin());

    let z_lo = -0.36_f64;
    let z_hi = 0.40_f64;
    let z_span = z_hi - z_lo;

    let mesh_nx = 28usize;
    let mesh_ny = 22usize;
    let mut pts_3d = vec![vec![[0.0; 3]; mesh_nx]; mesh_ny];
    let mut norm_grid = vec![vec![0.0; mesh_nx]; mesh_ny];

    for r in 0..mesh_ny {
        let v_raw = r as f64 / ((mesh_ny - 1) as f64);
        let v_sample = if reverse_y { 1.0 - v_raw } else { v_raw };
        let wy = -0.5 + v_raw;
        for c in 0..mesh_nx {
            let u_raw = c as f64 / ((mesh_nx - 1) as f64);
            let u_sample = if reverse_x { 1.0 - u_raw } else { u_raw };
            let wx = -0.5 + u_raw;
            let tv = sample_bicubic_clamped(&transformed_matrix, u_sample, v_sample);
            let tn = if (v_max - v_min).abs() < 1e-12 {
                0.5
            } else {
                ((tv - t_min) / t_span).clamp(0.0, 1.0)
            };
            let wz = z_lo + tn * z_span;
            pts_3d[r][c] = [wx, wy, wz];
            norm_grid[r][c] = tn;
        }
    }

    // Light direction in world coordinates (upper-front-left key light)
    let light = {
        let lx: f64 = -0.45;
        let ly: f64 = -0.55;
        let lz: f64 = 0.703_562_364;
        [lx, ly, lz]
    };

    struct QuadItem {
        depth: f64,
        pts_2d: [[f64; 2]; 4],
        norm_t: f64,
        shade: f64,
    }
    let mut quads = Vec::with_capacity((mesh_ny - 1) * (mesh_nx - 1));

    for r in 0..(mesh_ny - 1) {
        for c in 0..(mesh_nx - 1) {
            let p00 = pts_3d[r][c];
            let p10 = pts_3d[r][c + 1];
            let p11 = pts_3d[r + 1][c + 1];
            let p01 = pts_3d[r + 1][c];

            let ux = p10[0] - p00[0];
            let uy = p10[1] - p00[1];
            let uz = p10[2] - p00[2];
            let vx = p01[0] - p00[0];
            let vy = p01[1] - p00[1];
            let vz = p01[2] - p00[2];

            // Cross product u x v (with z upward when u=+x, v=+y -> u x v = +z)
            let mut nx_v = uy * vz - uz * vy;
            let mut ny_v = uz * vx - ux * vz;
            let mut nz_v = ux * vy - uy * vx;
            let n_len = (nx_v * nx_v + ny_v * ny_v + nz_v * nz_v).sqrt().max(1e-12);
            nx_v /= n_len;
            ny_v /= n_len;
            nz_v /= n_len;
            if nz_v < 0.0 {
                nx_v = -nx_v;
                ny_v = -ny_v;
                nz_v = -nz_v;
            }
            let ndotl = (nx_v * light[0] + ny_v * light[1] + nz_v * light[2]).max(0.0);
            let shade = (0.58 + 0.46 * ndotl).clamp(0.45, 1.08);

            let (q0, d0) = project_3d(
                p00[0], p00[1], p00[2], cos_yaw, sin_yaw, cos_pitch, sin_pitch,
            );
            let (q1, d1) = project_3d(
                p10[0], p10[1], p10[2], cos_yaw, sin_yaw, cos_pitch, sin_pitch,
            );
            let (q2, d2) = project_3d(
                p11[0], p11[1], p11[2], cos_yaw, sin_yaw, cos_pitch, sin_pitch,
            );
            let (q3, d3) = project_3d(
                p01[0], p01[1], p01[2], cos_yaw, sin_yaw, cos_pitch, sin_pitch,
            );

            let avg_depth = 0.25 * (d0 + d1 + d2 + d3);
            let avg_t = 0.25
                * (norm_grid[r][c]
                    + norm_grid[r][c + 1]
                    + norm_grid[r + 1][c + 1]
                    + norm_grid[r + 1][c]);
            quads.push(QuadItem {
                depth: avg_depth,
                pts_2d: [q0, q1, q2, q3],
                norm_t: avg_t,
                shade,
            });
        }
    }

    // Sort furthest (`largest depth`) first so nearer quads paint cleanly on top.
    quads.sort_by(|a, b| b.depth.total_cmp(&a.depth));

    // Compute bounding box of projected 3D cube corners to keep scale consistent on screen.
    let mut bx_min = f64::INFINITY;
    let mut bx_max = f64::NEG_INFINITY;
    let mut by_min = f64::INFINITY;
    let mut by_max = f64::NEG_INFINITY;
    for &cx in &[-0.5, 0.5] {
        for &cy in &[-0.5, 0.5] {
            for &cz in &[z_lo, z_hi] {
                let (pt, _) = project_3d(cx, cy, cz, cos_yaw, sin_yaw, cos_pitch, sin_pitch);
                bx_min = bx_min.min(pt[0]);
                bx_max = bx_max.max(pt[0]);
                by_min = by_min.min(pt[1]);
                by_max = by_max.max(pt[1]);
            }
        }
    }

    // Determine back walls: choose the x-face and y-face with the larger depth!
    let (_, depth_x_neg) = project_3d(-0.5, 0.0, 0.0, cos_yaw, sin_yaw, cos_pitch, sin_pitch);
    let (_, depth_x_pos) = project_3d(0.5, 0.0, 0.0, cos_yaw, sin_yaw, cos_pitch, sin_pitch);
    let back_x = if depth_x_neg >= depth_x_pos {
        -0.5
    } else {
        0.5
    };
    let front_x = -back_x;

    let (_, depth_y_neg) = project_3d(0.0, -0.5, 0.0, cos_yaw, sin_yaw, cos_pitch, sin_pitch);
    let (_, depth_y_pos) = project_3d(0.0, 0.5, 0.0, cos_yaw, sin_yaw, cos_pitch, sin_pitch);
    let back_y = if depth_y_neg >= depth_y_pos {
        -0.5
    } else {
        0.5
    };
    let front_y = -back_y;

    let proj = |x: f64, y: f64, z: f64| -> [f64; 2] {
        project_3d(x, y, z, cos_yaw, sin_yaw, cos_pitch, sin_pitch).0
    };

    let back_walls = vec![
        // Floor
        vec![
            proj(-0.5, -0.5, z_lo),
            proj(0.5, -0.5, z_lo),
            proj(0.5, 0.5, z_lo),
            proj(-0.5, 0.5, z_lo),
        ],
        // Back X wall
        vec![
            proj(back_x, -0.5, z_lo),
            proj(back_x, 0.5, z_lo),
            proj(back_x, 0.5, z_hi),
            proj(back_x, -0.5, z_hi),
        ],
        // Back Y wall
        vec![
            proj(-0.5, back_y, z_lo),
            proj(0.5, back_y, z_lo),
            proj(0.5, back_y, z_hi),
            proj(-0.5, back_y, z_hi),
        ],
    ];

    // Grid lines on back walls & floor (5 Z subdivisions)
    let mut wall_grid_lines = Vec::new();
    for k in 1..5 {
        let zk = z_lo + (k as f64 / 5.0) * z_span;
        wall_grid_lines.push([proj(back_x, -0.5, zk), proj(back_x, 0.5, zk)]);
        wall_grid_lines.push([proj(-0.5, back_y, zk), proj(0.5, back_y, zk)]);
    }

    // X ticks along front_y floor edge (x in -0.5..0.5, y = front_y, z = z_lo)
    let col_order: Vec<usize> = if reverse_x {
        (0..cols).rev().collect()
    } else {
        (0..cols).collect()
    };
    let max_x_ticks = 8usize;
    let x_stride = cols.div_ceil(max_x_ticks).max(1);
    let mut x_ticks = Vec::new();
    for (vis_c, &orig_c) in col_order.iter().enumerate() {
        let u = vis_c as f64 / ((cols - 1) as f64);
        let wx = -0.5 + u;
        wall_grid_lines.push([proj(wx, -0.5, z_lo), proj(wx, 0.5, z_lo)]);
        if vis_c % x_stride == 0 || vis_c + 1 == cols {
            let p_edge = proj(wx, front_y, z_lo);
            let p_out = proj(wx, front_y + front_y.signum() * 0.06, z_lo);
            x_ticks.push(json!({
                "anchor": p_edge,
                "out": p_out,
                "label": col_labels[orig_c],
            }));
        }
    }

    // Y ticks along front_x floor edge (x = front_x, y in -0.5..0.5, z = z_lo)
    let row_order: Vec<usize> = if reverse_y {
        (0..rows).rev().collect()
    } else {
        (0..rows).collect()
    };
    let max_y_ticks = 8usize;
    let y_stride = rows.div_ceil(max_y_ticks).max(1);
    let mut y_ticks = Vec::new();
    for (vis_r, &orig_r) in row_order.iter().enumerate() {
        let v = vis_r as f64 / ((rows - 1) as f64);
        let wy = -0.5 + v;
        wall_grid_lines.push([proj(-0.5, wy, z_lo), proj(0.5, wy, z_lo)]);
        if vis_r % y_stride == 0 || vis_r + 1 == rows {
            let p_edge = proj(front_x, wy, z_lo);
            let p_out = proj(front_x + front_x.signum() * 0.06, wy, z_lo);
            y_ticks.push(json!({
                "anchor": p_edge,
                "out": p_out,
                "label": row_labels[orig_r],
            }));
        }
    }

    // Choose outer vertical Z post (either (back_x, front_y) or (front_x, back_y) with smaller screen x so labels sit cleanly on the left!)
    let cand_z1 = (back_x, front_y);
    let cand_z2 = (front_x, back_y);
    let (zx, zy) = if proj(cand_z1.0, cand_z1.1, z_lo)[0] <= proj(cand_z2.0, cand_z2.1, z_lo)[0] {
        cand_z1
    } else {
        cand_z2
    };
    let mut z_ticks = Vec::new();
    for k in 0..=4 {
        let frac = k as f64 / 4.0;
        let zk = z_lo + frac * z_span;
        let tv = t_min + frac * t_span;
        let dv = if use_log { 10_f64.powf(tv) } else { tv };
        let p_edge = proj(zx, zy, zk);
        let p_out = [p_edge[0] - 0.055, p_edge[1]];
        z_ticks.push(json!({
            "anchor": p_edge,
            "out": p_out,
            "label": format_num(dv),
        }));
    }

    // Project exact matrix data vertices for hover/pin inspection and optional vertex markers.
    let mut vertices = Vec::with_capacity(rows * cols);
    for (vis_r, &orig_r) in row_order.iter().enumerate() {
        let wy = -0.5 + (vis_r as f64 / ((rows - 1) as f64));
        for (vis_c, &orig_c) in col_order.iter().enumerate() {
            let wx = -0.5 + (vis_c as f64 / ((cols - 1) as f64));
            let val = matrix[orig_r][orig_c];
            let raw_v = raw_orig_opt
                .get(orig_r)
                .and_then(|r| r.get(orig_c))
                .copied()
                .flatten()
                .unwrap_or(val);
            let tv = transformed_matrix[orig_r][orig_c];
            let tn = if (v_max - v_min).abs() < 1e-12 {
                0.5
            } else {
                ((tv - t_min) / t_span).clamp(0.0, 1.0)
            };
            let wz = z_lo + tn * z_span;
            let pt2 = proj(wx, wy, wz);
            vertices.push(json!({
                "pos": pt2,
                "norm_t": tn,
                "row_label": row_labels[orig_r],
                "col_label": col_labels[orig_c],
                "col_index": orig_c,
                "val": val,
                "raw_val": raw_v,
            }));
        }
    }

    let quads_json: Vec<Value> = quads
        .into_iter()
        .map(|q| {
            json!({
                "pts": q.pts_2d,
                "t": q.norm_t,
                "shade": q.shade,
            })
        })
        .collect();

    json!({
        "valid": true,
        "yaw_deg": yaw_deg,
        "pitch_deg": pitch_deg,
        "use_log": use_log,
        "v_min": v_min,
        "v_max": v_max,
        "proj_bounds": [bx_min, bx_max, by_min, by_max],
        "back_walls": back_walls,
        "wall_grid": wall_grid_lines,
        "front_axes": [
            [proj(-0.5, front_y, z_lo), proj(0.5, front_y, z_lo)],
            [proj(front_x, -0.5, z_lo), proj(front_x, 0.5, z_lo)],
            [proj(zx, zy, z_lo), proj(zx, zy, z_hi)],
        ],
        "x_ticks": x_ticks,
        "y_ticks": y_ticks,
        "z_ticks": z_ticks,
        "quads": quads_json,
        "vertices": vertices,
    })
}

// ============================================================================
// Public Entry Point Called by CarbonPlotLayout::science_plan_json
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs:2290-2374
// Source file SHA-256: 3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe
// ============================================================================

pub fn compute_science_plan(
    request: &Value,
    units: &dyn crate::units::UnitResolver,
) -> crate::Result<Value> {
    let chart_type = request["chart_type"].as_str().unwrap_or("line_markers");
    let x_is_numeric = request["x_is_numeric"].as_bool().unwrap_or(false);
    let x_unit = request["x_unit"].as_str().unwrap_or("");
    let log_x = request["log_x"].as_bool().unwrap_or(false);
    let lang = request["lang"].as_str().unwrap_or("TR");
    let tr = !lang.eq_ignore_ascii_case("EN");

    let replicate_mode = request["replicate_mode"].as_str().unwrap_or("none");
    let fit_mode = request["fit_mode"].as_str().unwrap_or("none");

    if chart_type == "contour" {
        return Ok(json!({
            "replicate": {"active": false},
            "effective_series": [],
            "fits": [],
            "fit_notes": [],
            "contour": compute_contour_scene(request, tr),
            "surface_3d": Value::Null,
        }));
    }
    if chart_type == "surface_3d" {
        return Ok(json!({
            "replicate": {"active": false},
            "effective_series": [],
            "fits": [],
            "fit_notes": [],
            "contour": Value::Null,
            "surface_3d": compute_surface_3d_scene(request, tr),
        }));
    }

    let raw_series = parse_raw_series(request);
    let y2_names: HashSet<String> = request["y2_series"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();

    let (series_for_fit, effective_json, _eff_y2, replicate_summary) = if matches!(
        replicate_mode,
        "sd" | "se" | "ci95"
    ) {
        let (eff_raw, eff_json, eff_y2, summary) =
            aggregate_replicates(&raw_series, replicate_mode, x_is_numeric, &y2_names, tr);
        (eff_raw, eff_json, eff_y2, summary)
    } else {
        (
            raw_series,
            Vec::new(),
            Vec::new(),
            json!({"active": false, "mode": "none", "grouped_count": 0, "effective_y2_series": [], "note": ""}),
        )
    };

    let supports_fit = !matches!(chart_type, "heatmap" | "stacked_bar");
    let (fits, fit_notes) = if supports_fit && fit_mode != "none" {
        let is_bar = chart_type == "grouped_bar";
        compute_series_fits(
            units,
            &series_for_fit,
            fit_mode,
            x_is_numeric && !is_bar,
            x_unit,
            log_x && !is_bar,
            tr,
        )
    } else {
        (Vec::new(), Vec::new())
    };

    Ok(json!({
        "replicate": replicate_summary,
        "effective_series": effective_json,
        "fits": fits,
        "fit_notes": fit_notes,
        "contour": Value::Null,
        "surface_3d": Value::Null,
    }))
}

// Harness only, identical observer in original and flattened production copy.
// Raw values are observed before serde turns nonfinite numbers into null.
pub fn raw_probe(xs: &[f64], ys: &[f64], request: &Value) -> Vec<u64> {
    let mut out = Vec::new();
    for n in [0, 1, 16, 56] {
        for p in pchip_eval(xs, ys, n) {
            out.extend(p);
        }
    }
    for df in [0, 1, 2, 29, 30, 31, 100, 10000] {
        out.push(student_t_95(df));
    }
    let (r2, rmse) = r2_and_rmse(ys, ys);
    out.extend([r2, rmse]);
    out.push(sum_slice(ys));
    if !xs.is_empty() && xs.len() == ys.len() {
        if let Some((a, b)) = solve_exp_normalized(xs, ys) {
            out.extend([a, b]);
        }
    }
    let raw = parse_raw_series(request);
    for mode in ["sd", "se", "ci95"] {
        let (series, _, _, _) = aggregate_replicates(&raw, mode, true, &HashSet::new(), false);
        for s in series {
            for p in s.points {
                out.extend([p.x, p.y, p.raw_y, p.share_pct]);
            }
        }
    }
    if let Some((rl, cl, raw, _)) = parse_heatmap_grid(request) {
        if let Some(m) = fill_missing_matrix(&raw, rl.len(), cl.len()) {
            for row in &m {
                out.extend(row);
            }
            for u in [0.0, 0.1, 0.5, 0.9, 1.0] {
                for v in [0.0, 0.2, 0.5, 0.8, 1.0] {
                    out.push(sample_bicubic_clamped(&m, u, v));
                }
            }
        }
    }
    out.into_iter().map(f64::to_bits).collect()
}
