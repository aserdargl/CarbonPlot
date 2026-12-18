use carbonplot_core::inspection::InspectionPoint;
use carbonplot_core::numeric::display_value;
use pyo3::prelude::*;

type PointInput<'a> = (&'a str, &'a str, f64, f64, f64, f64, f64, i64);

#[pyfunction]
pub fn _carbon_plot_display_value(value: Option<f64>, digits: u8) -> String {
    display_value(value.unwrap_or(f64::NAN), usize::from(digits))
}

fn point(input: PointInput<'_>, pinned: bool) -> InspectionPoint<'_> {
    let (series, x_label, x, y, raw_y, share, error, samples) = input;
    InspectionPoint {
        series,
        x_label,
        x,
        y,
        raw_y,
        share,
        error,
        samples,
        pinned,
    }
}

#[pyfunction]
pub fn _carbon_plot_inspector_text(input: PointInput<'_>, pinned: bool) -> String {
    point(input, pinned).bar_text()
}

#[pyfunction(signature = (input, pinned, language, y_label, depth))]
pub fn _carbon_plot_hover_text(
    input: PointInput<'_>,
    pinned: bool,
    language: &str,
    y_label: &str,
    depth: Option<(Option<f64>, bool)>,
) -> (String, String, String) {
    point(input, pinned).hud_text(language, y_label, depth)
}
