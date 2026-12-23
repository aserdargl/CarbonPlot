//! Presentation choices shared by typed plots: series colors and axis scales.
use crate::{axes::main_tick_label, Error, Result};

/// Automatic series colors, in assignment order.
///
/// Every entry has at least 3:1 contrast on white. Neighboring entries, and any
/// two of the first four, stay distinguishable under simulated protanopia and
/// deuteranopia. Beyond eight series the order repeats, so give those explicit
/// styles or split them into panels.
pub const SERIES_COLORS: [[u8; 4]; 8] = [
    [37, 99, 235, 255],
    [192, 138, 0, 255],
    [22, 101, 52, 255],
    [224, 85, 154, 255],
    [185, 28, 28, 255],
    [240, 106, 29, 255],
    [74, 58, 167, 255],
    [13, 159, 119, 255],
];

/// Automatic color for the series at `index`.
pub fn series_color(index: usize) -> [u8; 4] {
    SERIES_COLORS[index % SERIES_COLORS.len()]
}

/// Per-series overrides. Unset fields follow the renderer's chart options.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SeriesStyle {
    /// Unpremultiplied RGBA.
    pub color: Option<[u8; 4]>,
    /// Line width in logical pixels.
    pub line_width: Option<f32>,
}

impl SeriesStyle {
    pub(super) fn json(self) -> serde_json::Value {
        let mut style = serde_json::Map::new();
        if let Some([r, g, b, _]) = self.color {
            style.insert("color".into(), format!("#{r:02x}{g:02x}{b:02x}").into());
        }
        if let Some(width) = self.line_width {
            style.insert("line_width".into(), width.into());
        }
        style.into()
    }
}

/// Coordinate transform of one numeric axis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum AxisScale {
    #[default]
    Linear,
    /// Base-10 logarithm. Samples must be positive.
    Log10,
    /// sign(x) * ln(1 + |x| / threshold).
    SymLog(f64),
}

impl AxisScale {
    pub(super) fn validate(self) -> Result<()> {
        match self {
            Self::SymLog(t) if !(t.is_finite() && t > 0.) => Err(Error::Axes(
                "Expected a finite positive symlog threshold".into(),
            )),
            _ => Ok(()),
        }
    }

    /// Transformed coordinate, or a non-finite value outside the axis domain.
    pub fn transform(self, v: f64) -> f64 {
        match self {
            Self::Linear => v,
            Self::Log10 if v < 0. => f64::NEG_INFINITY,
            Self::Log10 => v.log10(),
            Self::SymLog(t) => v.signum() * (v.abs() / t).ln_1p(),
        }
    }

    /// Original data value at a transformed coordinate.
    pub fn invert(self, v: f64) -> f64 {
        match self {
            Self::Linear => v,
            Self::Log10 => 10f64.powf(v),
            Self::SymLog(t) => v.signum() * v.abs().exp_m1() * t,
        }
    }

    /// Whether the axis can place `v`.
    pub fn accepts(self, v: f64) -> bool {
        v.is_finite() && (self != Self::Log10 || v > 0.)
    }

    /// Tick text in original units for a transformed coordinate.
    pub fn label(self, v: f64) -> String {
        if self == Self::Linear {
            return main_tick_label(v, 0, 0);
        }
        let raw = self.invert(v);
        let trim = |text: &str| text.trim_end_matches('0').trim_end_matches('.').to_owned();
        if raw == 0. {
            "0".into()
        } else if !(0.001..1e5).contains(&raw.abs()) {
            let text = format!("{raw:.3e}");
            match text.split_once('e') {
                Some((mantissa, exponent)) => format!("{}e{exponent}", trim(mantissa)),
                None => text,
            }
        } else {
            trim(&format!("{raw:.5}"))
        }
    }
}
