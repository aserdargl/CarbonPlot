use super::blend_pixel;
use tiny_skia::Pixmap;

// Coverage and reciprocal conventions follow the FreeType smooth rasterizer.
// https://github.com/freetype/freetype/blob/VER-2-13-3/src/smooth/ftgrays.c

pub(super) type Point = [i64; 2];
const PIXEL: i64 = 256;

#[derive(Clone, Copy, Default)]
struct Cell {
    height: i64,
    moment: i64,
}

/// Integrate edge fragments in the font rasterizer's upward 24.8 coordinate
/// system. Keep the reciprocal and coverage rounding on that grid.
pub(super) struct GlyphCoverage {
    cells: Vec<Cell>,
    bounds: [i64; 4],
    width: usize,
}

impl GlyphCoverage {
    pub(super) fn new([left, bottom, right, top]: [i64; 4]) -> Option<Self> {
        let width = usize::try_from(right - left + 1).ok()?;
        let height = usize::try_from(top - bottom).ok()?;
        let len = width.checked_mul(height)?;
        (width > 0 && height > 0 && len <= 2_000_000).then(|| Self {
            cells: vec![Cell::default(); len],
            bounds: [left, bottom, right, top],
            width,
        })
    }

    fn fragment(&mut self, [x, y]: Point, from: Point, to: Point) {
        let [left, bottom, right, top] = self.bounds;
        if !(bottom..top).contains(&y) || x >= right {
            return;
        }
        let slot = (y - bottom) as usize * self.width + (x - left + 1).max(0) as usize;
        let height = to[1] - from[1];
        self.cells[slot].height += height;
        self.cells[slot].moment += height * (from[0] + to[0]);
    }

    pub(super) fn edge(&mut self, start: Point, end: Point) {
        let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
        if dy == 0 {
            return;
        }
        let mut cell = start.map(|p| p >> 8);
        let last = end.map(|p| p >> 8);
        let mut entry = start.map(|p| p & 255);
        let reciprocal = |d: i64| if d == 0 { 0 } else { u32::MAX as i64 / d.abs() };
        let [rx, ry] = [reciprocal(dx), reciprocal(dy)];
        // Evaluate the line at the cell's corners and advance through the
        // exit edge. The strict inequalities assign each corner one exit.
        let mut cross = dx * entry[1] - dy * entry[0];
        let step_limit = (last[0] - cell[0]).abs() + (last[1] - cell[1]).abs();
        for _ in 0..step_limit {
            if cell == last {
                break;
            }
            let (exit, axis, direction) = if dx == 0 {
                ([entry[0], if dy > 0 { PIXEL } else { 0 }], 1, dy.signum())
            } else {
                let top = cross - dx * PIXEL;
                let right = cross + dy * PIXEL;
                let top_right = top + dy * PIXEL;
                if cross <= 0 && top > 0 {
                    ([0, ((-cross) * rx) >> 32], 0, -1)
                } else if top <= 0 && top_right > 0 {
                    ([((-top) * ry) >> 32, PIXEL], 1, 1)
                } else if right >= 0 && top_right <= 0 {
                    ([PIXEL, (right * rx) >> 32], 0, 1)
                } else {
                    ([(cross * ry) >> 32, 0], 1, -1)
                }
            };
            self.fragment(cell, entry, exit);
            cell[axis] += direction;
            entry = exit;
            entry[axis] -= direction * PIXEL;
            cross += direction * PIXEL * if axis == 0 { dy } else { -dx };
        }
        self.fragment(last, entry, end.map(|p| p & 255));
    }

    pub(super) fn paint(self, image: &mut Pixmap, color: [u8; 4]) {
        let [left, bottom, _, _] = self.bounds;
        let stride = image.width() as usize * 4;
        let bytes = image.data_mut();
        for (row, cells) in self.cells.chunks_exact(self.width).enumerate() {
            let y = (-bottom - row as i64 - 1) as usize;
            let mut height = cells[0].height;
            for (column, cell) in cells[1..].iter().enumerate() {
                height += cell.height;
                let signed = (height * (2 * PIXEL) - cell.moment) >> 9;
                let coverage = if signed < 0 { !signed } else { signed }.min(255) as u8;
                if coverage != 0 {
                    let offset = y * stride + (left as usize + column) * 4;
                    blend_pixel(&mut bytes[offset..offset + 4], color, coverage);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_glyph_rectangle_keeps_signed_coverage() {
        let mut target = Pixmap::new(2, 2).unwrap();
        let mut raster = GlyphCoverage::new([0, -2, 2, 0]).unwrap();
        let contour = [[64, -448], [320, -448], [320, -192], [64, -192], [64, -448]];
        for edge in contour.windows(2) {
            raster.edge(edge[0], edge[1]);
        }
        raster.paint(&mut target, [0, 0, 0, 255]);
        let alpha: Vec<_> = target
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect();
        assert_eq!(alpha, [47, 15, 143, 47]);
    }
}
