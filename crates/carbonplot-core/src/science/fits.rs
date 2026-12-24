// Preserve source loop/index arithmetic.
#![allow(clippy::needless_range_loop)]
use super::*;
use crate::numeric::{positive_span, small_unit, tolerance_scale};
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

fn magnitude(values: &[f64]) -> f64 {
    values.iter().fold(0.0_f64, |m, v| m.max(v.abs()))
}

fn r2_and_rmse(ys: &[f64], preds: &[f64]) -> (f64, f64) {
    let n = ys.len();
    if n == 0 || preds.len() != n {
        return (0.0, 0.0);
    }
    // The tolerances below are for data near one. Small data is lifted there.
    let unit = small_unit(magnitude(ys));
    let mean_y = sum_slice(ys) / (n as f64);
    let res_sq: Vec<f64> = ys
        .iter()
        .zip(preds.iter())
        .map(|(&y, &yh)| {
            let e = (y - yh) / unit;
            e * e
        })
        .collect();
    let tot_sq: Vec<f64> = ys
        .iter()
        .map(|&y| {
            let d = (y - mean_y) / unit;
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
    let rmse = (sse / (n as f64)).sqrt() * unit;
    (r2, rmse)
}

fn sample_fit_curve<F: Fn(f64) -> Option<f64>>(
    x_min: f64,
    x_max: f64,
    log_x: bool,
    eval: F,
) -> Vec<[f64; 2]> {
    let count = 96usize;
    if x_min == x_max {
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
    // Judge spacing against the sampled span. The distance from the origin
    // says nothing about whether two samples are distinct.
    let span = match sorted.as_slice() {
        [first, .., last] => last - first,
        _ => 0.0,
    };
    sorted.dedup_by(|a, b| (*a - *b).abs() <= 1e-11 * a.abs().max(b.abs()).max(1.0).min(span));
    sorted.len()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearFit {
    pub slope: f64,
    pub intercept: f64,
    pub r2: f64,
    pub rmse: f64,
}

/// Fit finite XY columns using the same least-squares kernel as the science plan.
pub fn linear_fit(entry: crate::main_plot::SeriesEntry<'_>) -> crate::Result<LinearFit> {
    use crate::error::{Axis, InputCode};
    entry.validate()?;
    let (fit, _) = linear_kernel(entry.x, entry.y, false)
        .map_err(|_| entry.error(InputCode::Singular, Some(Axis::X), None))?;
    if ![fit.slope, fit.intercept, fit.r2, fit.rmse]
        .iter()
        .all(|v| v.is_finite())
    {
        return Err(entry.error(InputCode::Overflow, None, None));
    }
    Ok(fit)
}

fn linear_kernel(
    xs: &[f64],
    ys: &[f64],
    tr: bool,
) -> Result<(LinearFit, impl Fn(f64) -> f64), String> {
    // Work in translated coordinates. Power-of-two scaling preserves low bits
    // and prevents squaring a very small (or very large) span directly.
    let axis = |values: &[f64]| {
        let mut origin = values[0];
        let mut span = values
            .iter()
            .fold(0.0_f64, |m, v| m.max((v - origin).abs()));
        if !span.is_finite() {
            origin = 0.0;
            span = values.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        }
        let scale = f64::from_bits(span.to_bits() & f64::INFINITY.to_bits()).max(f64::MIN_POSITIVE);
        (origin, if span == 0.0 { 1.0 } else { scale })
    };
    if xs.len() < 2 || xs.iter().all(|&x| x == xs[0]) {
        return Err(if tr {
            "doğrusal uydurma için en az 2 farklı X noktası gerekir".into()
        } else {
            "linear fit requires at least 2 distinct X points".into()
        });
    }
    let (ox, sx) = axis(xs);
    let (oy, sy) = axis(ys);
    let n = xs.len() as f64;
    let x = || xs.iter().map(|v| (v - ox) / sx);
    let y = || ys.iter().map(|v| (v - oy) / sy);
    let mx = compensated(x()) / n;
    let my = compensated(y()) / n;
    let xx = || x().map(|v| v - mx);
    let yy = || y().map(|v| v - my);
    let beta = compensated(xx().zip(yy()).map(|(a, b)| a * b)) / compensated(xx().map(|a| a * a));
    let slope = if beta == 0.0 { 0.0 } else { beta * (sy / sx) };
    let intercept = (-slope).mul_add(ox, oy) + (-beta).mul_add(mx, my) * sy;
    let sse = compensated(xx().zip(yy()).map(|(a, b)| beta.mul_add(a, -b).powi(2)));
    let sst = compensated(yy().map(|b| b * b));
    let r2 = if sst == 0.0 {
        1.0
    } else {
        (1.0 - sse / sst).clamp(0.0, 1.0)
    };
    let rmse = (sse / n).sqrt() * sy;
    let predict = move |v: f64| beta.mul_add((v - ox) / sx - mx, my).mul_add(sy, oy);
    Ok((
        LinearFit {
            slope,
            intercept,
            r2,
            rmse,
        },
        predict,
    ))
}

fn fit_linear_series(xs: &[f64], ys: &[f64], log_x: bool, tr: bool) -> Result<Value, String> {
    let (
        LinearFit {
            slope,
            intercept,
            r2,
            rmse,
        },
        predict,
    ) = linear_kernel(xs, ys, tr)?;
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let points = sample_fit_curve(x_min, x_max, log_x, |x| Some(predict(x)));

    let y_scale = magnitude(ys);
    let slope_text = format_scaled(slope, y_scale / (x_max - x_min));
    let eq = if intercept.abs() < 1e-12 * tolerance_scale(y_scale) {
        format!("y = {slope_text}·x")
    } else {
        format!("y = {slope_text}·x{}", signed_term(intercept, y_scale, ""))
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
    let span = positive_span(
        xs.iter().map(|&x| (x - mx).abs()).fold(0.0_f64, f64::max),
        1e-9,
    );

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
    let y_scale = magnitude(ys);
    let eq = format!(
        "y = {}·x²{}{}",
        format_scaled(a, y_scale * inv_s2),
        signed_term(b, y_scale * inv_s, "·x"),
        signed_term(c, y_scale, "")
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
    let span = positive_span(
        xs.iter().map(|&x| (x - mx).abs()).fold(0.0_f64, f64::max),
        1e-9,
    );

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
    let y_scale = magnitude(ys);
    let eq = format!(
        "y = {}·x³{}{}{}",
        format_scaled(a, y_scale * inv_s3),
        signed_term(b, y_scale * inv_s2, "·x²"),
        signed_term(c, y_scale * inv_s, "·x"),
        signed_term(d, y_scale, "")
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
    // The weights, damping and pivots are absolute, so solve near one.
    let unit = small_unit(magnitude(ys));
    let scaled: Vec<f64> = ys.iter().map(|y| y / unit).collect();
    let (alpha, beta) = solve_exp_unit(us, &scaled)?;
    Some((alpha * unit, beta))
}

fn solve_exp_unit(us: &[f64], ys: &[f64]) -> Option<(f64, f64)> {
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
    let span = positive_span(x_max - x_min, 1e-12);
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
                format_scaled(a, a),
                format_scaled(b.abs(), 1.0 / span)
            ),
            a,
        )
    } else {
        let sign_b = if b >= 0.0 { "" } else { "−" };
        (
            format!(
                "y = {}·e^({sign_b}{}·(x−{}))",
                format_scaled(alpha, alpha),
                format_scaled(b.abs(), 1.0 / span),
                format_scaled(x_min, x_min)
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
    let lspan = positive_span(x_max.ln() - lx0, 1e-12);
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
    let eq = format!(
        "y = {}·x^({sign_b}{})",
        format_scaled(a, a),
        format_num(b.abs())
    );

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
            format_scaled(pre_factor, pre_factor),
            format_num(ea_kj_mol)
        )
    } else {
        format!(
            "y = {}·exp(+{} kJ/mol / RT)",
            format_scaled(pre_factor, pre_factor),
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
    let x_min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let x_max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let x_unit = small_unit(x_max - x_min);
    let y_unit = small_unit(magnitude(ys));
    let us: Vec<f64> = xs.iter().map(|x| x / x_unit).collect();
    let vs: Vec<f64> = ys.iter().map(|y| y / y_unit).collect();
    let [a1, a2, x0, width] = solve_boltzmann_unit(&us, &vs);
    let [a1, a2, x0, width] = [a1 * y_unit, a2 * y_unit, x0 * x_unit, width * x_unit];
    let eval = |x: f64| -> Option<f64> {
        let z = ((x - x0) / width).clamp(-60.0, 60.0);
        Some(a2 + (a1 - a2) / (1.0 + z.exp()))
    };
    let preds: Vec<f64> = xs.iter().filter_map(|&x| eval(x)).collect();
    let (r2, rmse) = r2_and_rmse(ys, &preds);
    let points = sample_fit_curve(x_min, x_max, log_x, eval);
    let y_scale = magnitude(ys);
    let eq = format!(
        "y = {}{} / (1 + e^((x{})/{}))",
        format_scaled(a2, y_scale),
        signed_term(a1 - a2, y_scale, ""),
        signed_term(-x0, x_max - x_min, ""),
        format_scaled(width, x_max - x_min)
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

/// The step limits, damping and pivots are absolute, so both columns arrive
/// scaled to a span and magnitude of at least one half.
fn solve_boltzmann_unit(xs: &[f64], ys: &[f64]) -> [f64; 4] {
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
    let x0 = x0_init;
    let width = (span / 6.0).max(1e-6);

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

    cur_p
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

/// Model of [`curve_fit`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum FitModel {
    Linear,
    Quadratic,
    Cubic,
    /// y = a e^(b x)
    Exponential,
    /// y = a x^b, for positive X.
    Power,
    /// Activation energy from a rate against a temperature axis.
    Arrhenius(crate::units::KelvinAffine),
    /// Sigmoid between two plateaus.
    Boltzmann,
}

/// Result of [`curve_fit`].
#[derive(Debug, Clone, PartialEq)]
pub struct CurveFit {
    pub equation: String,
    pub r2: f64,
    pub rmse: f64,
    /// Named parameters in alphabetical order.
    pub params: Vec<(String, f64)>,
    /// Samples along the fitted curve.
    pub points: Vec<[f64; 2]>,
}

/// Fit `model` to the finite pairs of `x` and `y`. `log_x` spaces the samples
/// of the curve evenly on a logarithmic axis.
pub fn curve_fit(model: FitModel, x: &[f64], y: &[f64], log_x: bool) -> crate::Result<CurveFit> {
    struct Fixed(crate::units::KelvinAffine);
    impl crate::units::UnitResolver for Fixed {
        fn temperature_affine(&self, _: &str) -> crate::Result<crate::units::KelvinAffine> {
            Ok(self.0)
        }
    }
    let fail = |text: &str| crate::Error::Analysis(text.into());
    if x.len() != y.len() {
        return Err(fail("Expected equally sized columns"));
    }
    let pairs = x.iter().zip(y).filter(|(x, y)| {
        let placed = !log_x || **x > 0.0;
        x.is_finite() && y.is_finite() && placed
    });
    let (x, y): (Vec<f64>, Vec<f64>) = pairs.unzip();
    if x.is_empty() {
        return Err(fail("Expected at least one finite pair"));
    }
    let fit = match model {
        FitModel::Linear => fit_linear_series(&x, &y, log_x, false),
        FitModel::Quadratic => fit_poly2_series(&x, &y, log_x, false),
        FitModel::Cubic => fit_poly3_series(&x, &y, log_x, false),
        FitModel::Exponential => fit_exponential_series(&x, &y, log_x, false),
        FitModel::Power => fit_power_series(&x, &y, log_x, false),
        FitModel::Arrhenius(affine) => {
            fit_arrhenius_series(&Fixed(affine), &x, &y, "", log_x, false)
        }
        FitModel::Boltzmann => fit_boltzmann_series(&x, &y, log_x, false),
    };
    let fit = fit.map_err(crate::Error::Analysis)?;
    let number = |value: &Value| value.as_f64().unwrap_or(f64::NAN);
    let mut params: Vec<_> = fit["params"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| Some((name.clone(), value.as_f64()?)))
        .collect();
    params.sort_by(|a, b| a.0.cmp(&b.0));
    let points = fit["points"].as_array().into_iter().flatten();
    Ok(CurveFit {
        equation: fit["equation"].as_str().unwrap_or_default().to_owned(),
        r2: number(&fit["r2"]),
        rmse: number(&fit["rmse"]),
        params,
        points: points.map(|p| [number(&p[0]), number(&p[1])]).collect(),
    })
}

#[cfg(test)]
mod curve_fit_tests {
    use super::*;

    #[test]
    fn typed_fits_recover_parameters_and_skip_missing_pairs() {
        let x: Vec<f64> = (1..30).map(|i| f64::from(i) / 3.0).collect();
        let mut y: Vec<f64> = x.iter().map(|x| 2.0 * x.powf(1.5)).collect();
        y[4] = f64::NAN;
        let fit = curve_fit(FitModel::Power, &x, &y, false).unwrap();
        assert!(fit.r2 > 0.999_999 && fit.points.len() > 10);
        let value = |name: &str| fit.params.iter().find(|p| p.0 == name).unwrap().1;
        assert!((value("a") - 2.0).abs() < 1e-6 && (value("b") - 1.5).abs() < 1e-6);
        for model in [FitModel::Linear, FitModel::Quadratic, FitModel::Cubic] {
            assert!(curve_fit(model, &x, &y, true).unwrap().r2 > 0.9);
        }
        assert!(curve_fit(FitModel::Linear, &[1.0], &[1.0], false).is_err());
        assert!(curve_fit(FitModel::Linear, &[1.0], &[], false).is_err());
    }
}
