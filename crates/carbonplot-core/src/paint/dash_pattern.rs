//! Dash lengths and color phases shared by the 2D and 3D renderers.

fn base_pair(style: Option<i64>) -> Option<[f64; 2]> {
    match style {
        Some(2) => Some([6., 4.]),
        Some(3) => Some([1., 3.]),
        Some(101) => Some([4., 3.]),
        Some(102) => Some([8., 3.]),
        _ => None,
    }
}

/// The base pen preserves saved lengths verbatim. Unlike a color pattern, it
/// uses the long-dash default when only one custom length is present.
pub fn pen_dash_defaults(style: Option<i64>, has_override: bool) -> Option<[f64; 2]> {
    match style {
        Some(101 | 102) => base_pair(style),
        _ if has_override => base_pair(Some(102)),
        _ => None,
    }
}

pub fn plan(
    style: Option<i64>,
    saved: Option<[Option<f64>; 2]>,
    colors: usize,
    scale: f64,
) -> Option<([f64; 2], Vec<f64>)> {
    let [length, gap] = if let Some(saved) = saved {
        let defaults = base_pair(style).unwrap_or([6., 4.]);
        [0, 1].map(|axis| {
            saved[axis]
                .filter(|value| !value.is_nan())
                .map_or(defaults[axis], |value| {
                    value.round_ties_even().clamp(1., 30.)
                })
        })
    } else {
        base_pair(style)?
    };
    let cycle = length + gap;
    let off = gap + cycle * colors.saturating_sub(1) as f64;
    let offsets = (0..colors)
        .map(|index| {
            let offset = if index == 0 {
                0.
            } else {
                -(index as f64) * cycle
            };
            offset * scale
        })
        .collect();
    Some(([length * scale, off * scale], offsets))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_saved_defaults_rounding_and_color_phase() {
        assert_eq!(
            plan(Some(2), None, 3, 1.),
            Some(([6., 24.], vec![0., -10., -20.]))
        );
        assert_eq!(plan(Some(1), None, 3, 1.), None);
        assert_eq!(
            plan(Some(101), Some([Some(4.5), Some(f64::NAN)]), 2, 1.25),
            Some(([5., 12.5], vec![0., -8.75]))
        );
    }

    #[test]
    fn base_pen_keeps_builtin_styles_and_distinct_custom_defaults() {
        assert_eq!(pen_dash_defaults(Some(2), false), None);
        assert_eq!(pen_dash_defaults(Some(2), true), Some([8., 3.]));
        assert_eq!(pen_dash_defaults(Some(101), false), Some([4., 3.]));
        assert_eq!(pen_dash_defaults(None, true), Some([8., 3.]));
        assert_eq!(pen_dash_defaults(None, false), None);
    }
}
