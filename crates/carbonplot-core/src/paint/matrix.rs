/// Logical rectangles for heatmap and contour frames, based on host font measurements.
pub enum MatrixStyle {
    Heatmap,
    Contour,
}

pub struct MatrixFrame {
    pub grid: [f64; 4],
    pub title: [f64; 4],
    pub x_title: [f64; 4],
    pub y_origin: [f64; 2],
    pub y_title: [f64; 4],
    pub row_text_width: f64,
    pub row_elide_width: f64,
    pub colorbar_text_width: f64,
}

pub fn frame(
    [width, height]: [f64; 2],
    widest_row: f64,
    titled: bool,
    style: MatrixStyle,
) -> MatrixFrame {
    let (row_padding, right_margin, text_padding, colorbar_padding) = match style {
        MatrixStyle::Heatmap => (14., 88., 30., 28.),
        MatrixStyle::Contour => (16., 92., 32., 30.),
    };
    let label_extent = (widest_row + 16.).min(130.);
    let left = (label_extent + row_padding).max(68.) + 18.;
    let top = if titled { 38. } else { 20. };
    let grid_width = (width - left - right_margin).max(80.);
    let grid_height = (height - top - 52.).max(60.);
    MatrixFrame {
        grid: [left, top, grid_width, grid_height],
        title: [left, 6., grid_width, 24.],
        x_title: [left, top + grid_height + 26., grid_width, 20.],
        y_origin: [10., top + grid_height * 0.5],
        y_title: [-grid_height / 2., -9., grid_height, 18.],
        row_text_width: left - text_padding,
        row_elide_width: left - (text_padding + 2.),
        colorbar_text_width: right_margin - colorbar_padding,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_retains_the_small_canvas_limits_and_contour_margins() {
        let heatmap = frame([100., 90.], 12., false, MatrixStyle::Heatmap);
        assert_eq!(heatmap.grid, [86., 20., 80., 60.]);
        assert_eq!(heatmap.row_text_width, 56.);
        assert_eq!(heatmap.row_elide_width, 54.);
        let contour = frame([800., 600.], 160., true, MatrixStyle::Contour);
        assert_eq!(contour.grid, [164., 38., 544., 510.]);
        assert_eq!(contour.title, [164., 6., 544., 24.]);
        assert_eq!(contour.x_title, [164., 574., 544., 20.]);
        assert_eq!(contour.y_origin, [10., 293.]);
        assert_eq!(contour.y_title, [-255., -9., 510., 18.]);
        assert_eq!(contour.colorbar_text_width, 62.);
    }
}
