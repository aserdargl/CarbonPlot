//! Look of everything around the data.
use crate::layer::Rgba;
use carbonplot_core::main_plot::SERIES_COLORS;
use serde::{Deserialize, Serialize};

/// Which sides of the plot have a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameStyle {
    #[default]
    Box,
    /// Left and bottom sides only.
    Open,
    None,
}

/// Colors, text sizes and frame. Sizes in points follow the output density.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub background: Rgba,
    /// Color of the frame, ticks and text.
    pub ink: Rgba,
    pub grid: Rgba,
    /// Dash and gap of grid lines in multiples of their width. Empty for solid lines.
    pub grid_dash: Vec<f64>,
    pub minor_grid: Rgba,
    pub legend_background: Rgba,
    pub legend_border: Rgba,
    pub legend_text: Rgba,
    /// Automatic series colors in assignment order.
    pub palette: Vec<Rgba>,
    pub title_size: f32,
    pub label_size: f32,
    pub tick_size: f32,
    pub legend_size: f32,
    pub frame: FrameStyle,
    pub frame_width: f64,
    /// Tick length in logical pixels. Negative ticks point into the plot.
    pub tick_length: f64,
    /// Line width for series without their own, in logical pixels.
    pub line_width: f32,
    /// Marker diameter for series without their own, in logical pixels.
    pub marker_size: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            background: [255; 4],
            ink: [24, 33, 47, 255],
            grid: [0, 0, 0, 92],
            grid_dash: vec![4., 2.],
            minor_grid: [209, 213, 219, 41],
            legend_background: [255, 255, 255, 245],
            legend_border: [100, 116, 139, 255],
            legend_text: [17, 24, 39, 255],
            palette: SERIES_COLORS.to_vec(),
            title_size: 10.,
            label_size: 10.,
            tick_size: 8.,
            legend_size: 10.,
            frame: FrameStyle::Box,
            frame_width: 1.,
            tick_length: 4.,
            line_width: 1.8,
            marker_size: 7.,
        }
    }
}

impl Theme {
    pub const NAMES: [&'static str; 6] = [
        "default",
        "dark",
        "minimal",
        "journal",
        "presentation",
        "grayscale",
    ];

    /// One of [`Theme::NAMES`].
    pub fn named(name: &str) -> Option<Self> {
        let base = Self::default();
        Some(match name {
            "default" => base,
            "dark" => Self {
                background: [17, 22, 31, 255],
                ink: [214, 221, 232, 255],
                grid: [148, 163, 184, 70],
                minor_grid: [148, 163, 184, 28],
                legend_background: [27, 34, 46, 240],
                legend_border: [82, 96, 117, 255],
                legend_text: [226, 232, 240, 255],
                // The same hues, light enough for a dark background.
                palette: vec![
                    [96, 156, 255, 255],
                    [232, 178, 40, 255],
                    [76, 190, 120, 255],
                    [244, 132, 186, 255],
                    [240, 98, 98, 255],
                    [250, 150, 86, 255],
                    [160, 146, 246, 255],
                    [64, 205, 170, 255],
                ],
                ..base
            },
            "minimal" => Self {
                ink: [55, 65, 81, 255],
                grid: [0, 0, 0, 28],
                grid_dash: Vec::new(),
                minor_grid: [0, 0, 0, 12],
                legend_background: [255, 255, 255, 0],
                legend_border: [255, 255, 255, 0],
                frame: FrameStyle::Open,
                ..base
            },
            "journal" => Self {
                ink: [0, 0, 0, 255],
                grid: [0; 4],
                minor_grid: [0; 4],
                legend_background: [255, 255, 255, 0],
                legend_border: [255, 255, 255, 0],
                legend_text: [0, 0, 0, 255],
                title_size: 9.,
                label_size: 9.,
                tick_size: 8.,
                legend_size: 8.,
                tick_length: -4.,
                line_width: 1.4,
                marker_size: 5.5,
                ..base
            },
            "presentation" => Self {
                title_size: 18.,
                label_size: 15.,
                tick_size: 12.,
                legend_size: 13.,
                frame_width: 1.6,
                tick_length: 6.,
                line_width: 3.2,
                marker_size: 11.,
                ..base
            },
            "grayscale" => Self {
                ink: [0, 0, 0, 255],
                palette: vec![
                    [0, 0, 0, 255],
                    [110, 110, 110, 255],
                    [165, 165, 165, 255],
                    [65, 65, 65, 255],
                    [140, 140, 140, 255],
                ],
                ..base
            },
            _ => return None,
        })
    }

    pub fn color(&self, index: usize) -> Rgba {
        match self.palette.len() {
            0 => self.ink,
            count => self.palette[index % count],
        }
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        let sizes = [
            self.title_size,
            self.label_size,
            self.tick_size,
            self.legend_size,
            self.line_width,
            self.marker_size,
        ];
        if !sizes.iter().all(|v| v.is_finite() && *v > 0. && *v <= 400.)
            || !(self.frame_width.is_finite() && self.frame_width > 0.)
            || !self.tick_length.is_finite()
            || !self.grid_dash.len().is_multiple_of(2)
            || !self.grid_dash.iter().all(|v| v.is_finite() && *v > 0.)
        {
            return Err("Expected positive theme sizes and pairs of positive dash lengths");
        }
        Ok(())
    }
}
