use carbonplot_core::library::{column_titles, dataset_title};
use numpy::{IntoPyArray, PyArray1};
use pyo3::{
    class::{PyTraverseError, PyVisit},
    prelude::*,
    types::{PyDict, PyFloat, PyIterator, PyTuple},
};

type HostRow = (String, Py<PyAny>, Py<PyArray1<f64>>);
pub(crate) mod input;

fn metadata(mapping: &Bound<'_, PyDict>, key: &str, default: &str) -> PyResult<String> {
    match mapping.get_item(key)? {
        Some(value) if value.is_truthy()? => Ok(value.str()?.to_str()?.to_owned()),
        _ => Ok(default.to_owned()),
    }
}

fn number(point: &Bound<'_, PyAny>, key: &str) -> PyResult<f64> {
    let value = point.get_item(key)?;
    value
        .extract()
        .or_else(|_| value.py().get_type::<PyFloat>().call1((value,))?.extract())
}

#[pyclass(module = "carbonplot_native")]
pub(crate) struct LibrarySeries {
    series: Option<Py<PyIterator>>,
    numeric: bool,
    banner: String,
}

#[pymethods]
impl LibrarySeries {
    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<HostRow>> {
        let Some(series) = &self.series else {
            return Ok(None);
        };
        for series in series.bind(py).clone() {
            let series = series?;
            let series = series.cast::<PyDict>()?;
            if let Some(enabled) = series.get_item("enabled")? {
                if !enabled.is_truthy()? {
                    continue;
                }
            }
            let Some(points) = series.get_item("points")? else {
                continue;
            };
            if !points.is_truthy()? {
                continue;
            }
            let mut y = Vec::new();
            let x = if self.numeric {
                let mut x = Vec::new();
                for point in points.try_iter()? {
                    let point = point?;
                    x.push(number(&point, "x")?);
                    y.push(number(&point, "y")?);
                }
                x.into_pyarray(py).into_any().unbind()
            } else {
                let mut x = Vec::new();
                for point in points.try_iter()? {
                    let point = point?;
                    x.push(point.get_item("x_label")?.str()?.to_str()?.to_owned());
                    y.push(number(&point, "y")?);
                }
                x.into_pyobject(py)?.into_any().unbind()
            };
            let title = dataset_title(&self.banner, &metadata(series, "name", "Series")?);
            return Ok(Some((title, x, y.into_pyarray(py).unbind())));
        }
        self.series = None;
        Ok(None)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        visit.call(&self.series)
    }

    fn __clear__(&mut self) {
        self.series = None;
    }
}

#[pyfunction]
pub(crate) fn _carbon_plot_library_datasets(
    analysis: &Bound<'_, PyDict>,
    x_override: &str,
    y_override: &str,
) -> PyResult<([String; 2], String, LibrarySeries)> {
    let x = metadata(analysis, "suggested_x_label", "X")?;
    let y = metadata(analysis, "suggested_y_label", "Y")?;
    let unit = metadata(analysis, "x_unit", "")?;
    let banner = metadata(analysis, "banner", "")?;
    let numeric = match analysis.get_item("x_is_numeric")? {
        Some(value) => value.is_truthy()?,
        None => false,
    };
    let series = analysis
        .get_item("series")?
        .unwrap_or_else(|| PyTuple::empty(analysis.py()).into_any())
        .try_iter()?
        .unbind();
    let titles = column_titles(x_override, y_override, &x, &y).map(str::to_owned);
    Ok((
        titles,
        unit,
        LibrarySeries {
            series: Some(series),
            numeric,
            banner,
        },
    ))
}
