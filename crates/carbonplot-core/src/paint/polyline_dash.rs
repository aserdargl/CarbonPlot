//! Dash segmentation in logical pixels. Each source move resets the phase.

use super::polyline_outline::Stroke;

type Point = [f64; 2];
const MAX_REPETITIONS: f64 = 10_000.;

fn bounds_overlap(a: Point, b: Point, clip: [Point; 2]) -> bool {
    (0..2).all(|i| a[i].max(b[i]) > clip[0][i] && a[i].min(b[i]) < clip[1][i])
}

fn segment_hits(mut a: Point, mut b: Point, clip: [Point; 2]) -> bool {
    if !bounds_overlap(a, b, clip) {
        return false;
    }
    if a[0] == b[0] || a[1] == b[1] {
        return true;
    }
    if a[1] > b[1] {
        std::mem::swap(&mut a, &mut b);
    }
    let delta = [b[0] - a[0], b[1] - a[1]];
    let cross = |x: f64, y: f64| (x - a[0]) * delta[1] - (y - a[1]) * delta[0];
    let [lo, hi] = clip;
    let (left, right) = if a[0] < b[0] {
        (cross(lo[0], hi[1]), cross(hi[0], lo[1]))
    } else {
        (cross(lo[0], lo[1]), cross(hi[0], hi[1]))
    };
    (left < 0. && right > 0.) || (left > 0. && right < 0.)
}

pub enum DenseDash {
    Normal,
    Invisible,
    HalfAlpha,
}

pub fn dense_dash(
    runs: &[&[f64]],
    width: f64,
    pattern: &[f64],
    extent: [i32; 2],
    [scale, offset]: [f64; 2],
    cosmetic: bool,
) -> DenseDash {
    let period = pattern.iter().take(32).map(|v| v.max(0.)).sum::<f64>() * width;
    if period.abs() <= 1e-12 {
        return DenseDash::Invisible;
    }
    let view = if cosmetic {
        extent.map(f64::from)
    } else {
        extent.map(|v| f64::from(v) / scale)
    };
    if view[0].max(view[1]) / period <= MAX_REPETITIONS {
        return DenseDash::Normal;
    }
    let translation = if cosmetic { offset } else { 0. };
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for point in runs.iter().flat_map(|run| run.as_chunks::<2>().0.iter()) {
        for axis in 0..2 {
            low[axis] = low[axis].min(point[axis]);
            high[axis] = high[axis].max(point[axis]);
        }
    }
    let (left, right) = if cosmetic {
        (0., view[0])
    } else {
        (-offset / scale, view[0] - offset / scale)
    };
    let x = (high[0] + translation + width).min(right) - (low[0] + translation - width).max(left);
    let y = (high[1] + width).min(view[1]) - (low[1] - width).max(0.);
    if x > 0. && y > 0. && x.max(y) / period > MAX_REPETITIONS {
        DenseDash::HalfAlpha
    } else {
        DenseDash::Normal
    }
}

pub fn dash_runs(
    runs: &[&[f64]],
    stroke: Stroke,
    pattern: &[f64],
    phase: f64,
    extent: [i32; 2],
    [scale, offset]: [f64; 2],
) -> Option<Vec<Vec<f64>>> {
    if !(scale.is_finite() && scale > 0. && offset.is_finite()) {
        return None;
    }
    let longest = pattern.iter().copied().fold(0., f64::max) * stroke.width;
    let padding = stroke.width.max(stroke.miter_limit) * longest;
    let clip = [
        [-offset / scale - padding, -padding],
        [
            (f64::from(extent[0]) - offset) / scale + padding,
            f64::from(extent[1]) / scale + padding,
        ],
    ];
    dash_segments(runs, stroke, pattern, phase, Some(clip))
}

pub fn dash_runs_unclipped(
    runs: &[&[f64]],
    stroke: Stroke,
    pattern: &[f64],
    phase: f64,
) -> Option<Vec<Vec<f64>>> {
    dash_segments(runs, stroke, pattern, phase, None)
}

fn dash_segments(
    runs: &[&[f64]],
    stroke: Stroke,
    pattern: &[f64],
    phase: f64,
    clip: Option<[Point; 2]>,
) -> Option<Vec<Vec<f64>>> {
    if !(pattern.len() >= 2
        && pattern.len() <= 32
        && pattern.len().is_multiple_of(2)
        && pattern.iter().all(|n| n.is_finite() && *n > 0.)
        && phase.is_finite()
        && stroke.width.is_finite()
        && stroke.width > 0.
        && stroke.miter_limit.is_finite())
    {
        return None;
    }
    let lengths: Vec<_> = pattern.iter().map(|value| value * stroke.width).collect();
    let period: f64 = lengths.iter().sum();
    let inverse_period = 1. / period;
    if !(period.is_finite() && period > 1e-12) {
        return None;
    }
    let mut initial_offset = (phase * stroke.width) % period;
    if !initial_offset.is_finite() {
        return None;
    }
    if initial_offset < 0. {
        initial_offset += period;
    }
    let mut initial_dash = 0;
    while initial_offset >= lengths[initial_dash] {
        initial_offset -= lengths[initial_dash];
        initial_dash = (initial_dash + 1) % lengths.len();
    }

    let mut result: Vec<Vec<f64>> = Vec::new();
    for run in runs {
        if !run.len().is_multiple_of(2) || !run.iter().all(|v| v.is_finite() && v.abs() <= 1e100) {
            return None;
        }
        let mut points = run.as_chunks::<2>().0.iter().map(|p| [p[0], p[1]]);
        let Some(mut start) = points.next() else {
            continue;
        };
        let mut move_to = start;
        let mut drawing = false;
        let (mut dash, mut consumed) = (initial_dash, initial_offset);
        let (mut position, mut begin) = (0., 0.);
        for end in points {
            let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
            let length = dx.hypot(dy);
            let stop = begin + length;
            let hidden = clip.is_some_and(|clip| !segment_hits(start, end, clip));
            let repetitions = length * inverse_period;
            if hidden || repetitions > MAX_REPETITIONS {
                // Preserve phase on omitted segments without walking every dash.
                let remainder = length - repetitions.floor() * period;
                for step in 1..=lengths.len() {
                    if position >= stop {
                        break;
                    }
                    let at = position + lengths[dash] - consumed - begin;
                    if at > remainder {
                        consumed = lengths[dash] - (at - remainder);
                        position = stop;
                    } else {
                        position = if step < lengths.len() {
                            at + begin
                        } else {
                            stop
                        };
                        consumed = 0.;
                        dash = (dash + 1) % lengths.len();
                    }
                }
                if hidden {
                    drawing = false;
                } else {
                    if !drawing {
                        result.push(move_to.to_vec());
                        drawing = true;
                    }
                    result.last_mut()?.extend(end);
                }
                move_to = end;
            } else {
                let mut remaining_steps = lengths.len() * (MAX_REPETITIONS as usize + 2);
                while position < stop {
                    remaining_steps = remaining_steps.checked_sub(1)?;
                    let continuing = consumed > 0.;
                    let paint = dash.is_multiple_of(2);
                    let at = position + lengths[dash] - consumed - begin;
                    let target = if at > length {
                        consumed = lengths[dash] - (at - length);
                        position = stop;
                        end
                    } else {
                        position = at + begin;
                        consumed = 0.;
                        dash = (dash + 1) % lengths.len();
                        let t = at / length;
                        [start[0] + t * dx, start[1] + t * dy]
                    };
                    if paint {
                        if clip.is_none_or(|clip| bounds_overlap(move_to, target, clip)) {
                            if !continuing || !drawing {
                                result.push(move_to.to_vec());
                                drawing = true;
                            }
                            result.last_mut()?.extend(target);
                        } else {
                            drawing = false;
                        }
                    }
                    move_to = target;
                }
            }
            begin = stop;
            start = end;
        }
    }
    // Zero-length dash elements have no stroke.
    result.retain(|run| {
        run.as_chunks::<2>()
            .0
            .iter()
            .any(|point| point != &run[..2])
    });
    Some(result)
}
