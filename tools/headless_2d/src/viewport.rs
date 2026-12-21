//! Toolkit-independent window input in logical pixels.
//! Hosts own capture, repaint and persistence. The returned view feeds Chart::render.
use carbonplot_core::navigation::{pan_bounds, wheel_zoom_bounds};

#[derive(Clone, Copy, Debug)]
pub struct Drag {
    start: [f64; 2],
    domain: [f64; 4],
    size: [f64; 2],
}
impl Drag {
    pub fn begin(start: [f64; 2], domain: [f64; 4], plot: [f64; 4]) -> Self {
        Self {
            start,
            domain,
            size: [plot[2], plot[3]],
        }
    }
    pub fn at(self, cursor: [f64; 2]) -> [f64; 4] {
        pan_bounds(
            self.domain,
            [cursor[0] - self.start[0], cursor[1] - self.start[1]],
            self.size,
            [false, false],
        )
    }
}

pub fn zoom(
    domain: [f64; 4],
    plot: [f64; 4],
    cursor: [f64; 2],
    angle: i32,
    pixels: i32,
) -> Option<[f64; 4]> {
    wheel_zoom_bounds(domain, plot, cursor, [false, false], angle, pixels)
}

#[test]
fn drag_from_anchor() {
    let drag = Drag::begin([5., 5.], [0., 10., 0., 10.], [0., 0., 100., 100.]);
    assert_eq!(drag.at([15., 5.]), [-1., 9., 0., 10.]);
    assert_eq!(drag.at([5., 5.]), [0., 10., 0., 10.]);
}
