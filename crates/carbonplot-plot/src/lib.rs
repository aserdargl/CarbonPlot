//! Native half of `import carbonplot`. The Python half describes a chart as
//! JSON with number columns and this module draws it.
use carbonplot_core::{science, units::KelvinAffine};
use carbonplot_headless_2d::{
    encode_png_to,
    ramps::RAMP_NAMES,
    spec::{ChartSpec, PageSpec},
    types::engineering,
    Chart, Theme, SANS,
};
use numpy::{PyArray1, PyReadonlyArray1};
use pyo3::{exceptions::PyValueError, prelude::*, types::PyBytes};
use std::sync::Arc;

fn invalid(error: impl ToString) -> PyErr {
    PyValueError::new_err(error.to_string())
}

type Column<'py> = PyReadonlyArray1<'py, f64>;

fn attached(page: &str, columns: &[Column<'_>]) -> PyResult<PageSpec> {
    let mut page = PageSpec::parse(page).map_err(invalid)?;
    let columns = columns.iter().map(|c| Ok(c.as_slice()?.into()));
    let columns: Vec<Arc<[f64]>> = columns.collect::<PyResult<_>>()?;
    page.attach(&columns).map_err(invalid)?;
    Ok(page)
}

/// Report mistakes in a chart whose layers may not all exist yet.
#[pyfunction]
fn check(py: Python<'_>, chart: &str, columns: Vec<Column<'_>>) -> PyResult<()> {
    let page = attached(chart, &columns)?;
    let check = |chart: &ChartSpec| -> Result<(), String> {
        let (layers, options) = chart.build()?;
        match Chart::from_layers(layers, SANS, &options) {
            // Notes alone have no extent. A later layer brings one.
            Err(error) if !error.contains("at least one finite value on its axes") => {
                Err(error.into())
            }
            _ => Ok(()),
        }
    };
    py.detach(|| page.charts.iter().try_for_each(check))
        .map_err(invalid)
}

/// Draw a page as `svg`, `pdf` or `png`.
#[pyfunction]
fn render<'py>(
    py: Python<'py>,
    page: &str,
    columns: Vec<Column<'py>>,
    format: &str,
    scale: f32,
    font: Option<&[u8]>,
) -> PyResult<Bound<'py, PyBytes>> {
    let page = attached(page, &columns)?;
    let font = font.unwrap_or(SANS);
    let draw = || -> Result<Vec<u8>, String> {
        let panels = page.prepare(font)?;
        let mut output = Vec::new();
        match format {
            "svg" => panels.write_svg(&mut output),
            "pdf" => panels.write_pdf(&mut output),
            "png" => {
                let image = panels.render(scale)?;
                let size = [image.width(), image.height()];
                let density = (3780. * scale).round() as u32;
                encode_png_to(&mut output, image.data(), size, density, true)
            }
            _ => return Err(format!("Unknown format {format:?}")),
        }
        .map_err(|e| e.to_string())?;
        Ok(output)
    };
    let output = py.detach(draw).map_err(invalid)?;
    Ok(PyBytes::new(py, &output))
}

type Pair<'py> = (Bound<'py, PyArray1<f64>>, Bound<'py, PyArray1<f64>>);

/// Frequencies that cover the corners of a transfer function.
#[pyfunction]
fn corner_frequencies(
    py: Python<'_>,
    numerator: Vec<f64>,
    denominator: Vec<f64>,
) -> Bound<'_, PyArray1<f64>> {
    let omega = engineering::corner_frequencies(&numerator, &denominator);
    PyArray1::from_vec(py, omega)
}

/// Real and imaginary part of a transfer function.
#[pyfunction]
fn response<'py>(
    py: Python<'py>,
    numerator: Vec<f64>,
    denominator: Vec<f64>,
    omega: Column<'py>,
) -> PyResult<Pair<'py>> {
    let omega = omega.as_slice()?;
    let [re, im] = engineering::response(&numerator, &denominator, omega).map_err(invalid)?;
    Ok((PyArray1::from_vec(py, re), PyArray1::from_vec(py, im)))
}

type Fit = (String, f64, f64, Vec<(String, f64)>, Vec<[f64; 2]>);

/// Equation, R², RMS error, parameters and curve of a fit. The model names
/// match those of the `fit` layer.
#[pyfunction]
fn fit(
    py: Python<'_>,
    x: Column<'_>,
    y: Column<'_>,
    model: &str,
    offset: f64,
    log_x: bool,
) -> PyResult<Fit> {
    use science::FitModel as Model;
    let model = match model {
        "linear" => Model::Linear,
        "quadratic" => Model::Quadratic,
        "cubic" => Model::Cubic,
        "exponential" => Model::Exponential,
        "power" => Model::Power,
        "boltzmann" => Model::Boltzmann,
        "arrhenius" => Model::Arrhenius(KelvinAffine::new(1., offset).map_err(invalid)?),
        _ => return Err(invalid(format!("Unknown fit model {model:?}"))),
    };
    let (x, y) = (x.as_array().to_vec(), y.as_array().to_vec());
    let fit = py.detach(|| science::curve_fit(model, &x, &y, log_x));
    let fit = fit.map_err(invalid)?;
    Ok((fit.equation, fit.r2, fit.rmse, fit.params, fit.points))
}

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add("COLOR_RAMPS", RAMP_NAMES.to_vec())?;
    m.add("THEMES", Theme::NAMES.to_vec())?;
    m.add_function(wrap_pyfunction!(check, m)?)?;
    m.add_function(wrap_pyfunction!(render, m)?)?;
    m.add_function(wrap_pyfunction!(corner_frequencies, m)?)?;
    m.add_function(wrap_pyfunction!(response, m)?)?;
    m.add_function(wrap_pyfunction!(fit, m)?)
}
