use super::*;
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
    pairs.dedup_by(|a, b| crate::numeric::is_flat(a.0, b.0));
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
        let hi = crate::numeric::positive_span(pairs[i + 1].0 - pairs[i].0, 1e-12);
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

#[cfg(test)]
#[test]
fn band_interpolation_keeps_narrow_x() {
    let (x, y) = ([1., 2., 4., 7.], [2., 8., 4., 6.]);
    let expected = pchip_eval(&x, &y, 56);
    for scale in [1e-9, 1e-13, 1e-30] {
        let actual = pchip_eval(&x.map(|v| v * scale), &y, 56);
        assert_eq!(actual.len(), 56);
        for (a, b) in actual.iter().zip(&expected) {
            assert!((a[1] - b[1]).abs() < 1e-9, "{scale:e}");
        }
    }
    // Rounding twins still merge into one sample.
    assert_eq!(pchip_eval(&[0.3, 0.1 + 0.2], &[1., 2.], 56).len(), 1);
}

#[derive(Clone, Debug)]
pub(super) struct RawPoint {
    pub(super) col_index: usize,
    pub(super) replicate_index: usize,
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
                    replicate_index: pt["replicate_index"].as_u64().unwrap_or(col_index as u64)
                        as usize,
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

fn uncertainty(values: impl Iterator<Item = f64>, mean: f64, n: usize) -> (f64, f64, f64) {
    if n < 2 {
        return (0., 0., 0.);
    }
    let squares = values.map(|value| (value - mean) * (value - mean));
    let sd = (compensated(squares) / (n - 1) as f64).max(0.).sqrt();
    let se = sd / (n as f64).sqrt();
    (sd, se, student_t_95(n - 1) * se)
}

fn selected_error(mode: &str, (sd, se, ci95): (f64, f64, f64)) -> f64 {
    match mode {
        "sd" => sd,
        "se" => se,
        "ci95" => ci95,
        _ => 0.,
    }
}

pub(super) fn aggregate_replicates(
    raw_series: &[RawSeries],
    replicate_mode: &str,
    x_is_numeric: bool,
    paired_xy: bool,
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
    let statistic = replicate_mode.strip_suffix("_xy").unwrap_or(replicate_mode);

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
                let bkey = if x_is_numeric && !paired_xy {
                    if pt.x == 0.0 {
                        0u64
                    } else {
                        pt.x.to_bits()
                    }
                } else if paired_xy {
                    pt.replicate_index as u64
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
        if x_is_numeric && !paired_xy {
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

            let (sd, se, ci95) = uncertainty(ys.iter().copied(), mean_y, n);
            let err = selected_error(statistic, (sd, se, ci95));
            let (mean_x, x_err) = if paired_xy {
                let offsets = || samples.iter().map(|point| point.x - first.x);
                let mean_offset = compensated(offsets()) / n as f64;
                (
                    first.x + mean_offset,
                    selected_error(statistic, uncertainty(offsets(), mean_offset, n)),
                )
            } else {
                (first.x, 0.)
            };
            let err_low = mean_y - err;
            let err_high = mean_y + err;
            min_y = min_y.min(err_low);
            max_y = max_y.max(err_high);

            let xv = if x_is_numeric {
                mean_x
            } else {
                first.col_index as f64
            };
            pchip_xs.push(xv);
            pchip_mean.push(mean_y);
            pchip_low.push(err_low);
            pchip_high.push(err_high);

            pts_raw.push(RawPoint {
                col_index: first.col_index,
                replicate_index: first.replicate_index,
                x_label: first.x_label.clone(),
                x: mean_x,
                y: mean_y,
                raw_y: mean_raw_y,
                share_pct: mean_share,
            });
            let mut point = json!({
                "col_index": first.col_index,
                "x_label": first.x_label,
                "x": mean_x,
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
            });
            if paired_xy && x_err > 0. && x_err.is_finite() {
                point["x_err_low"] = json!(mean_x - x_err);
                point["x_err_high"] = json!(mean_x + x_err);
            }
            pts_json.push(point);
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

    let note = if statistic != replicate_mode && !paired_xy {
        if tr {
            "Yatay hata için sayısal X eksenli çizgi veya dağılım grafiği gerekir."
        } else {
            "Horizontal error requires a line or scatter plot with a numeric X axis."
        }
        .to_string()
    } else if grouped_series_count == 0 && !raw_series.is_empty() {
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
