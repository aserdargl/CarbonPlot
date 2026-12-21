// Preserve source loop/index arithmetic and tuple schema.
#![allow(clippy::needless_range_loop, clippy::type_complexity)]
use super::*;
use crate::numeric::{is_flat, positive_span};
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
        if dv == 0.0 {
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
    let flat = is_flat(v_min, v_max);
    let t_span = if flat {
        (t_max - t_min).max(1e-12)
    } else {
        positive_span(t_max - t_min, 1e-12)
    };

    let levels_count = request["contour_levels"]
        .as_u64()
        .unwrap_or(10)
        .clamp(4, 24) as usize;

    let nx = 56usize;
    let ny = 44usize;
    let mut field = vec![vec![0.0; nx]; ny];
    let mut band_indices = Vec::with_capacity(nx * ny);
    let x_knots = crate::matrix_axis::field_knots(&col_labels);
    let y_knots = crate::matrix_axis::field_knots(&row_labels);

    for r in 0..ny {
        let v = crate::matrix_axis::field_index(y_knots.as_deref(), r as f64 / ((ny - 1) as f64));
        for c in 0..nx {
            let u =
                crate::matrix_axis::field_index(x_knots.as_deref(), c as f64 / ((nx - 1) as f64));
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
    if !flat {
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
                "label": format_scaled(dv, v_min.abs().max(v_max.abs())),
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
    let flat = is_flat(v_min, v_max);
    let t_span = if flat {
        (t_max - t_min).max(1e-12)
    } else {
        positive_span(t_max - t_min, 1e-12)
    };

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
            let tn = if flat {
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
            "label": format_scaled(dv, v_min.abs().max(v_max.abs())),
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
            let tn = if flat {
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
