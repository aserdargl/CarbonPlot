use serde::Deserialize;
use tiny_skia::{Path, PathBuilder, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerShape {
    #[default]
    Circle,
    Square,
    Diamond,
    Triangle,
    Pentagon,
    TriangleDown,
    Hexagon,
    Star,
    Plus,
    Cross,
}

/// Marker dimensions are logical pixels and colors are unpremultiplied RGBA.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MarkerStyle {
    pub shape: MarkerShape,
    pub diameter: f32,
    pub outline: Option<[u8; 4]>,
    pub outline_width: f32,
}

impl Default for MarkerStyle {
    fn default() -> Self {
        Self {
            shape: MarkerShape::Circle,
            diameter: 8.8,
            outline: None,
            outline_width: 1.3,
        }
    }
}

impl MarkerStyle {
    pub(crate) fn path(self) -> Option<Path> {
        if !self.diameter.is_finite()
            || self.diameter <= 0.0
            || self.outline.is_some()
                && (!self.outline_width.is_finite() || self.outline_width <= 0.0)
        {
            return None;
        }
        let r = self.diameter * 0.5;
        match self.shape {
            MarkerShape::Circle => PathBuilder::from_circle(0.0, 0.0, r),
            MarkerShape::Square => {
                let r = r * 0.88;
                Rect::from_ltrb(-r, -r, r, r).map(PathBuilder::from_rect)
            }
            MarkerShape::Diamond => {
                let r = r * 1.12;
                polygon([[0.0, -r], [r, 0.0], [0.0, r], [-r, 0.0]])
            }
            MarkerShape::Triangle => {
                let r = r * 1.12;
                polygon([[0.0, -r], [r * 0.95, r * 0.78], [-r * 0.95, r * 0.78]])
            }
            MarkerShape::TriangleDown => {
                let r = r * 1.12;
                polygon([[0.0, r], [-r * 0.95, -r * 0.78], [r * 0.95, -r * 0.78]])
            }
            MarkerShape::Hexagon => polygon((0..6).map(|index| {
                let (sin, cos) = (std::f32::consts::FRAC_PI_3 * index as f32).sin_cos();
                [r * cos, r * sin]
            })),
            MarkerShape::Star => polygon((0..10).map(|index| {
                let radius = r * if index % 2 == 0 { 1.2 } else { 0.5 };
                let angle = std::f32::consts::PI * (0.2 * index as f32 - 0.5);
                [radius * angle.cos(), radius * angle.sin()]
            })),
            MarkerShape::Plus | MarkerShape::Cross => {
                let half = r * 0.24;
                let arms = [
                    [half, r],
                    [half, half],
                    [r, half],
                    [r, -half],
                    [half, -half],
                    [half, -r],
                    [-half, -r],
                    [-half, -half],
                    [-r, -half],
                    [-r, half],
                    [-half, half],
                    [-half, r],
                ];
                let turn = if matches!(self.shape, MarkerShape::Cross) {
                    std::f32::consts::FRAC_1_SQRT_2
                } else {
                    0.0
                };
                polygon(arms.map(|[x, y]| {
                    if turn == 0.0 {
                        [x, y]
                    } else {
                        [turn * (x - y), turn * (x + y)]
                    }
                }))
            }
            MarkerShape::Pentagon => polygon((0..5).map(|index| {
                let angle = (-90.0_f64 + f64::from(index) * 72.0).to_radians();
                [
                    (f64::from(r) * angle.cos()) as f32,
                    (f64::from(r) * angle.sin()) as f32,
                ]
            })),
        }
    }

    pub(crate) fn outline_margin(self) -> f32 {
        self.outline.map_or(0.0, |_| self.outline_width * 0.5)
    }
}

fn polygon(vertices: impl IntoIterator<Item = [f32; 2]>) -> Option<Path> {
    let mut path = PathBuilder::new();
    for (index, [x, y]) in vertices.into_iter().enumerate() {
        if index == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.close();
    path.finish()
}
