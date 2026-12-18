//! Raster viewport policy once the host supplies device-space corners.

/// Intersect device-space corners with the available raster backing.
/// Integer coverage uses a padded envelope. Plain clips use Qt point rounding.
pub fn clip_bounds(
    surface: [i32; 4],
    corners: [f64; 4],
    coverage_padding: Option<i32>,
) -> Option<[i32; 4]> {
    let mut rounded = [0; 4];
    for (axis, value) in corners.into_iter().enumerate() {
        if !value.is_finite() {
            return None;
        }
        let edge = if let Some(padding) = coverage_padding {
            if axis < 2 {
                value.floor() - f64::from(padding)
            } else {
                value.ceil() + f64::from(padding)
            }
        } else {
            // Round after adding half, including values immediately below a tie.
            (value + 0.5_f64.copysign(value)).trunc()
        };
        rounded[axis] = edge as i32;
    }
    Some([
        surface[0].max(rounded[0]),
        surface[1].max(rounded[1]),
        surface[2].min(rounded[2]),
        surface[3].min(rounded[3]),
    ])
}

pub fn wide_pen_eligible(
    style: u8,
    supported_outline: bool,
    solid_brush: bool,
    width: f64,
    cosmetic: bool,
    scale: f64,
    allow_dashes: bool,
) -> bool {
    (style == 1 || (allow_dashes && style != 0))
        && supported_outline
        && solid_brush
        && (cosmetic || width * scale > 1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clip_rounding_and_mask_expansion_use_the_original_corners() {
        let surface = [0, 0, 48, 55];
        let clip = [0.5_f64.next_down(), 1.5, 30.5, 55.5];
        assert_eq!(clip_bounds(surface, clip, None), Some([1, 2, 31, 55]));
        assert_eq!(clip_bounds(surface, clip, Some(1)), Some([0, 0, 32, 55]));
        assert_eq!(clip_bounds(surface, clip, Some(0)), Some([0, 1, 31, 55]));
        assert_eq!(clip_bounds(surface, [0., 0., f64::NAN, 1.], None), None);
    }

    #[test]
    fn native_pen_policy_keeps_the_device_pixel_threshold() {
        assert!(!wide_pen_eligible(1, true, true, 0.5, false, 2., true));
        assert!(wide_pen_eligible(1, true, true, 0.5, true, 2., true));
        assert!(!wide_pen_eligible(2, true, true, 2., false, 2., false));
        assert!(wide_pen_eligible(2, true, true, 2., false, 2., true));
    }
}
