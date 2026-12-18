//! Color preparation with the raster adapter's 16-bit rounding.

pub(super) fn luminance(rgb: [u8; 3]) -> f64 {
    let [red, green, blue] = rgb.map(f64::from);
    0.299 * red + 0.587 * green + 0.114 * blue
}

pub fn sample_rgb(stops: &[[u8; 3]], position: f64) -> [u8; 3] {
    match stops {
        [] => [2, 132, 199],
        [color] => *color,
        _ => {
            // The original clamp selects the last stop for NaN.
            let clamped = if position.is_nan() {
                1.
            } else {
                position.clamp(0., 1.)
            };
            let scaled = clamped * (stops.len() - 1) as f64;
            let index = (scaled.floor() as usize).min(stops.len() - 2);
            let fraction = scaled - index as f64;
            std::array::from_fn(|channel| {
                let a = f64::from(stops[index][channel]);
                let b = f64::from(stops[index + 1][channel]);
                (a + (b - a) * fraction).round_ties_even() as u8
            })
        }
    }
}

pub fn premultiply([r, g, b, alpha]: [u16; 4]) -> [u16; 4] {
    let channel = |value: u16| {
        let product = u32::from(value) * u32::from(alpha);
        ((product + (product >> 16) + 32768) >> 16) as u16
    };
    [channel(r), channel(g), channel(b), alpha]
}

fn channel8(value: u16) -> u32 {
    (u32::from(value) + 128) / 257
}

fn to_argb([r, g, b, a]: [u16; 4]) -> u32 {
    channel8(a) << 24 | channel8(r) << 16 | channel8(g) << 8 | channel8(b)
}

pub fn premultiplied_argb(color: [u16; 4]) -> u32 {
    to_argb(premultiply(color))
}

pub fn stroke_colors(
    mut source: [u16; 4],
    dashed: bool,
    width: f64,
    cosmetic: bool,
    has_mask: bool,
    dash_alpha_override: Option<u16>,
) -> (u32, u32, u32) {
    let premultiplied = premultiply(source);
    let color = to_argb(premultiplied);
    let half_alpha = if dashed {
        source[3] = dash_alpha_override.unwrap_or_else(|| ((channel8(source[3]) / 2) * 257) as u16);
        premultiplied_argb(source)
    } else {
        color
    };
    let cosmetic_color = if cosmetic && width > 0. && width < 1. && !has_mask {
        let opacity = (width * 256.) as u32;
        to_argb(premultiplied.map(|channel| ((u32::from(channel) * opacity) >> 8) as u16))
    } else {
        color
    };
    (color, half_alpha, cosmetic_color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_alpha_and_fractional_cosmetic_alpha_follow_raster_rounding() {
        let color = [65535, 32768, 0, 32768];
        assert_eq!(
            stroke_colors(color, true, 0.5, true, false, None),
            (0x80804000, 0x40402000, 0x40402000)
        );
        assert_eq!(
            stroke_colors(color, false, 0.5, true, true, None),
            (0x80804000, 0x80804000, 0x80804000)
        );
        assert_eq!(premultiply([65535, 65535, 65535, 0]), [0, 0, 0, 0]);
        assert_eq!(
            stroke_colors([0, 0, 54367, 43935], true, 2.5, false, true, Some(21840)).1,
            0x55000046
        );
    }
}
