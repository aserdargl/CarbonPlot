//! Select original source intervals for individual raster bands.

pub const BLOCK_SIZE: usize = 256;
const ORDERED_STRIP_WIDTH: i64 = 64;
const UNORDERED_STRIP_WIDTH: i64 = 96;
const IMAGE_GUTTER: i32 = 4;
const FULL_SURFACE_BUDGET: usize = 128 * 1024 * 1024;
const PROJECTION_BUDGET: usize = 64 * 1024 * 1024;
const SCREEN_WORKERS: usize = 12;
const EXPORT_WORKERS: usize = 32;
type Interval = (usize, usize);

pub struct StripSchedule {
    pub full_device: bool,
    pub lefts: Vec<f64>,
    pub rights: Vec<f64>,
    /// Visible and backing X bounds in physical pixels, in draw order.
    pub backings: Vec<[i32; 4]>,
}

pub fn schedule(
    ordered: usize,
    series: usize,
    width: i32,
    device_bytes: usize,
    full_format_supported: bool,
    [left, plot_width]: [f64; 2],
    margin: f64,
    scale: f64,
) -> Option<StripSchedule> {
    let full_device = ordered < series;
    if width < 0
        || !scale.is_finite()
        || scale <= 0.
        || (full_device && (device_bytes > FULL_SURFACE_BUDGET || !full_format_supported))
    {
        return None;
    }
    let strip_width = if ordered == 0 && series > 1 {
        UNORDERED_STRIP_WIDTH
    } else {
        ORDERED_STRIP_WIDTH
    };
    let to_index = |value: f64| {
        (value.is_finite() && value >= i64::MIN as f64 && value < -(i64::MIN as f64))
            .then_some(value as i64)
    };
    let first = to_index(((left - margin) * scale / strip_width as f64).floor())?
        .checked_mul(strip_width)?;
    let last = to_index(((left + plot_width + margin) * scale).ceil())?;
    let span = last.checked_sub(first)?;
    if !(1..=32_768).contains(&span) {
        return None;
    }
    let mut schedule = StripSchedule {
        full_device,
        lefts: Vec::new(),
        rights: Vec::new(),
        backings: Vec::new(),
    };
    for pixel in (first..last).step_by(strip_width as usize) {
        let end = pixel.checked_add(strip_width)?;
        let lo = pixel.clamp(0, i64::from(width)) as i32;
        let hi = end.clamp(0, i64::from(width)) as i32;
        schedule.lefts.push(pixel as f64 / scale);
        schedule.rights.push(end as f64 / scale);
        schedule.backings.push([
            lo,
            hi,
            lo.saturating_sub(IMAGE_GUTTER).max(0),
            hi.saturating_add(IMAGE_GUTTER).min(width),
        ]);
    }
    Some(schedule)
}

/// None keeps the existing full-device fallback for excessively repeated work.
pub fn share_projection(
    full_device: bool,
    visits: usize,
    points: usize,
    antialias: bool,
    pens: &[(bool, f64)],
    scale: f64,
) -> Option<bool> {
    let samples = points as f64;
    if full_device && visits as f64 > 2.5 * samples {
        return None;
    }
    Some(
        full_device
            && pens.len() > 1
            && visits as f64 >= samples / 3.
            && points <= PROJECTION_BUDGET / 24
            && antialias
            && pens
                .iter()
                .all(|&(cosmetic, width)| !cosmetic && width * scale <= 1.),
    )
}

pub fn worker_limit(exporting: bool, scale: f64, full_device: bool, tasks: usize) -> usize {
    if exporting && scale >= 2. && !full_device && tasks > SCREEN_WORKERS {
        EXPORT_WORKERS
    } else {
        SCREEN_WORKERS
    }
}

#[derive(Clone, Copy)]
pub struct View {
    pub domain: [f64; 4],
    pub plot: [f64; 4],
}

impl View {
    fn project_x(self, value: f64) -> f64 {
        ((value - self.domain[0])
            / crate::numeric::positive_span(self.domain[1] - self.domain[0], 1e-12))
            * self.plot[2]
            + self.plot[0]
    }

    fn project_y(self, value: f64) -> f64 {
        (self.plot[1] + self.plot[3])
            - ((value - self.domain[2])
                / crate::numeric::positive_span(self.domain[3] - self.domain[2], 1e-12))
                * self.plot[3]
    }
}

fn ordered_interval(x: &[f64], left: f64, right: f64, view: View) -> Interval {
    // Search the forward projection. The inverse can round across a sample
    // when the axis has a large origin or several samples share a pixel.
    let start = x.partition_point(|&value| view.project_x(value) < left);
    let stop = x.partition_point(|&value| view.project_x(value) <= right);
    (start.saturating_sub(1), (stop + 1).min(x.len()))
}

fn push_parts(parts: &mut Vec<Interval>, breaks: &[isize], (start, stop): Interval) {
    if stop.saturating_sub(start) < 2 {
        return;
    }
    let from = breaks.partition_point(|&value| value <= start as isize);
    let to = breaks.partition_point(|&value| value < stop as isize);
    let mut first = start;
    for last in breaks[from..to]
        .iter()
        .map(|&value| value as usize)
        .chain([stop])
    {
        if last - first >= 2 {
            parts.push((first, last));
        }
        first = last;
    }
}

pub fn strips(
    x: &[f64],
    breaks: &[isize],
    blocks: Option<(&[f64], &[f64], [f64; 2])>,
    lefts: &[f64],
    rights: &[f64],
    margin: f64,
    view: View,
) -> Option<(Vec<Vec<Interval>>, usize)> {
    if lefts.len() != rights.len() {
        return None;
    }
    let projected = if let Some((low, high, y)) = blocks {
        if low.len() != high.len() || low.len() != x.len().div_ceil(BLOCK_SIZE) {
            return None;
        }
        let mut bounds = Vec::with_capacity(low.len());
        for (&low, &high) in low.iter().zip(high) {
            let pair = [view.project_x(low), view.project_x(high)];
            if !pair.iter().all(|x| x.abs() <= 1e100) {
                return None;
            }
            bounds.push(pair);
        }
        if !y
            .into_iter()
            .all(|value| view.project_y(value).abs() <= 1e100)
        {
            return None;
        }
        Some(bounds)
    } else {
        None
    };
    let mut bands = Vec::with_capacity(lefts.len());
    let mut visits = 0;
    for (&left, &right) in lefts.iter().zip(rights) {
        let (left, right) = (left - margin, right + margin);
        let mut parts = Vec::new();
        if let Some(bounds) = &projected {
            let mut first = None;
            for block in 0..=bounds.len() {
                if bounds
                    .get(block)
                    .is_some_and(|&[low, high]| low <= right && high >= left)
                {
                    first.get_or_insert(block);
                } else if let Some(start) = first.take() {
                    // Include endpoints of segments that cross block seams.
                    push_parts(
                        &mut parts,
                        breaks,
                        (
                            (start * BLOCK_SIZE).saturating_sub(1),
                            (block * BLOCK_SIZE + 1).min(x.len()),
                        ),
                    );
                }
            }
        } else {
            push_parts(&mut parts, breaks, ordered_interval(x, left, right, view));
        }
        visits += parts
            .iter()
            .map(|&(start, stop)| stop - start)
            .sum::<usize>();
        bands.push(parts);
    }
    Some((bands, visits))
}

pub fn viewport_parts(
    x: &[f64],
    breaks: &[isize],
    backwards_run: bool,
    margin: f64,
    view: View,
) -> Option<Vec<Interval>> {
    let mut parts = Vec::new();
    let mut start = 0;
    for end in breaks.iter().map(|&value| value as usize).chain([x.len()]) {
        let run = x.get(start..end)?;
        if backwards_run {
            parts.push((start, end));
        } else {
            let (low, high) = ordered_interval(
                run,
                view.plot[0] - margin,
                view.plot[0] + view.plot[2] + margin,
                view,
            );
            if high.saturating_sub(low) >= 2 {
                parts.push((start + low, start + high));
            }
        }
        start = end;
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_strip_gutters_and_respects_full_surface_budget() {
        let plan = schedule(1, 1, 130, 200, true, [65., 70.], 0., 1.).unwrap();
        assert!(!plan.full_device);
        assert_eq!(plan.lefts, [64., 128.]);
        assert_eq!(plan.rights, [128., 192.]);
        assert_eq!(plan.backings, [[64, 128, 60, 130], [128, 130, 124, 130]]);
        let unordered = schedule(0, 2, 130, 200, true, [65., 70.], 0., 1.).unwrap();
        assert!(unordered.full_device);
        assert_eq!(unordered.lefts, [0., 96.]);
        assert!(schedule(0, 2, 130, FULL_SURFACE_BUDGET + 1, true, [65., 70.], 0., 1.).is_none());
    }

    #[test]
    fn projection_and_worker_thresholds_match_screen_and_export() {
        let pens = [(false, 0.5), (false, 0.5)];
        assert_eq!(
            share_projection(true, 101, 300, true, &pens, 2.),
            Some(true)
        );
        assert_eq!(
            share_projection(true, 99, 300, true, &pens, 2.),
            Some(false)
        );
        assert_eq!(share_projection(true, 751, 300, true, &pens, 2.), None);
        assert_eq!(worker_limit(true, 2., false, 12), 12);
        assert_eq!(worker_limit(true, 2., false, 13), 32);
        assert_eq!(worker_limit(true, 2., true, 13), 12);
    }
}
