#![allow(clippy::needless_borrow)]
// Preserve the source transport expression.
// Adapted from Datenburg carbon_plot_transport.rs; only owned storage/module changed.
//! Owned native snapshots at the host boundary, without a JSON text round trip.
//! Public dict/list/scalar contents remain identical to the JSON API.
use numpy::{IntoPyArray, PyReadonlyArray1, PyUntypedArrayMethods};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple},
};
use serde_json::{Map, Value};
use std::collections::HashMap;

const OWNED_ARRAY_THRESHOLD: usize = 100_000;
const PYTHON_SEQUENCE_BATCH: usize = 32_768;

#[pyclass(name = "_CarbonPlotCurveProjection", frozen)]
pub(crate) struct CurveProjection(carbonplot_core::coordinates::CurveProjection);

#[pymethods]
impl CurveProjection {
    #[new]
    #[pyo3(signature=(viewport, domain, log_axes, reversed, y_break))]
    fn new(
        viewport: [f64; 4],
        domain: [f64; 4],
        log_axes: [bool; 2],
        reversed: [bool; 2],
        y_break: Option<[f64; 5]>,
    ) -> Self {
        Self(carbonplot_core::coordinates::CurveProjection {
            viewport,
            domain,
            log_axes,
            reversed,
            y_break,
        })
    }

    fn _screen_x(&self, axis_value: f64) -> f64 {
        self.0.screen_x(axis_value)
    }

    fn _screen_y(&self, axis_value: f64) -> f64 {
        self.0.screen_y(axis_value)
    }

    fn batch(
        &self,
        points: &Bound<'_, PyAny>,
        start: usize,
        end: usize,
        numeric_x: bool,
        smoothed: bool,
    ) -> PyResult<Vec<[f64; 2]>> {
        let py = points.py();
        if !smoothed {
            if let Ok(native) = points.cast::<CarbonPlotPoints>() {
                let native = native.get();
                return py
                    .detach(|| {
                        native
                            .points
                            .curve_coordinates(start..end, numeric_x)
                            .map(|points| self.project(points))
                    })
                    .ok_or_else(|| {
                        PyValueError::new_err("Invalid CarbonPlot curve projection range")
                    });
            }
        }
        let mut coordinates = Vec::with_capacity(end.saturating_sub(start));
        for index in start..end {
            let point = points.get_item(index)?;
            let (x, y) = if smoothed {
                (point.get_item(0)?, point.get_item(1)?)
            } else if numeric_x {
                (point.get_item("x")?, point.get_item("y")?)
            } else {
                (
                    point.call_method1("get", ("col_index", 0.))?,
                    point.get_item("y")?,
                )
            };
            coordinates.push([curve_number(x)?, curve_number(y)?]);
        }
        Ok(py.detach(|| self.project(coordinates)))
    }

    fn grouped_widths(&self, slots: usize) -> [f64; 2] {
        carbonplot_core::bars::grouped_widths(&self.0, slots)
    }

    fn grouped_bars(
        &self,
        py: Python<'_>,
        widths: [f64; 2],
        slot: usize,
        baseline: f64,
        margin: f64,
        points: Vec<[f64; 2]>,
    ) -> Vec<Option<([f64; 4], f64, f64)>> {
        py.detach(|| {
            points
                .into_iter()
                .map(|point| {
                    carbonplot_core::bars::grouped_bar(
                        &self.0, widths, slot, baseline, margin, point,
                    )
                })
                .collect()
        })
    }

    fn confidence_bounds(
        &self,
        py: Python<'_>,
        points: Vec<([f64; 2], [f64; 2])>,
    ) -> Vec<([f64; 2], [f64; 2])> {
        py.detach(|| {
            points
                .into_iter()
                .filter_map(|(center, bounds)| self.0.confidence_bounds(center, bounds))
                .collect()
        })
    }

    fn curve_error_lines(
        &self,
        py: Python<'_>,
        points: Vec<carbonplot_core::uncertainty::PointBounds>,
        reverse_clip: bool,
    ) -> PyResult<Vec<carbonplot_core::uncertainty::Line>> {
        py.detach(|| self.0.curve_error_lines(&points, reverse_clip))
            .map_err(crate::value_error)
    }

    fn grouped_error_lines(
        &self,
        center: f64,
        value: f64,
        bounds: [f64; 2],
        bar_width: f64,
    ) -> Option<[carbonplot_core::uncertainty::Line; 3]> {
        self.0
            .vertical_error_lines(center, value, bounds, (bar_width * 0.28).clamp(2.2, 4.2))
    }

    fn fit_segments(
        &self,
        py: Python<'_>,
        points: Vec<[f64; 2]>,
        use_log_x: bool,
    ) -> Vec<Vec<[f64; 2]>> {
        let mut projection = self.0.clone();
        projection.log_axes[0] = use_log_x;
        py.detach(|| carbonplot_core::fit_overlay::segments(&projection, points))
    }
}

#[pyclass(name = "_CarbonPlotStackedBars")]
pub(crate) struct StackedBars(carbonplot_core::bars::StackedBars);

#[pymethods]
impl StackedBars {
    #[new]
    fn new(projection: PyRef<'_, CurveProjection>, categories: usize) -> Self {
        Self(carbonplot_core::bars::StackedBars::new(
            projection.0.clone(),
            categories,
        ))
    }

    fn batch(&mut self, py: Python<'_>, points: Vec<(i64, f64)>) -> Vec<Option<[f64; 4]>> {
        py.detach(|| {
            points
                .into_iter()
                .map(|(category, value)| self.0.bar(category, value))
                .collect()
        })
    }

    fn positive_totals(&self) -> Vec<f64> {
        self.0.positive_totals().to_vec()
    }
}

impl CurveProjection {
    fn project(&self, points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
        points
            .into_iter()
            .filter_map(|point| self.0.project(point))
            .collect()
    }
}

fn curve_number(value: Bound<'_, PyAny>) -> PyResult<f64> {
    value
        .extract()
        .or_else(|_| value.py().get_type::<PyFloat>().call1((&value,))?.extract())
}

#[pyclass(name = "_CarbonPlotCurveLabelInputs")]
#[derive(Default)]
pub(crate) struct CurveLabelInputs {
    inputs: carbonplot_core::render_jobs::CurveLabelInputs,
    packed: Vec<u8>,
}

fn curve_label_values(
    points: &Bound<'_, PyAny>,
    start: usize,
    length: usize,
) -> PyResult<Vec<f64>> {
    let end = start
        .checked_add(length)
        .ok_or_else(|| PyValueError::new_err("Invalid CarbonPlot curve label range"))?;
    if let Ok(native) = points.cast::<CarbonPlotPoints>() {
        let native = native.get();
        return points
            .py()
            .detach(|| native.points.ordinate_values(start..end))
            .ok_or_else(|| PyValueError::new_err("Invalid CarbonPlot curve label range"));
    }
    (start..end)
        .map(|index| curve_number(points.get_item(index)?.get_item("y")?))
        .collect()
}

#[pymethods]
impl CurveLabelInputs {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    fn append<'py>(
        &mut self,
        points: &Bound<'py, PyAny>,
        start: usize,
        projected: Vec<[f64; 2]>,
    ) -> PyResult<Bound<'py, PyBytes>> {
        let py = points.py();
        let values = curve_label_values(points, start, projected.len())?;
        let bytes = py.detach(|| self.inputs.append(projected, values))?;
        Ok(PyBytes::new(py, &bytes))
    }

    fn push(
        &mut self,
        points: &Bound<'_, PyAny>,
        start: usize,
        projected: Vec<[f64; 2]>,
    ) -> PyResult<()> {
        let values = curve_label_values(points, start, projected.len())?;
        points
            .py()
            .detach(|| self.inputs.append_to(&mut self.packed, projected, values))?;
        Ok(())
    }

    fn labels(&self) -> Vec<String> {
        self.inputs.labels().to_vec()
    }

    fn layout(
        &self,
        py: Python<'_>,
        widths: Vec<f64>,
        plot: [f64; 4],
        check_cancelled: Py<PyAny>,
    ) -> PyResult<Vec<(String, [f64; 4])>> {
        check_cancelled.bind(py).call0()?;
        py.detach(|| {
            self.inputs.layout(widths, plot, &self.packed, &mut || {
                Python::attach(|py| check_cancelled.bind(py).call0().map(|_| ()))
            })
        })
    }
}

// Python objects must be read with the GIL. Give the GUI a chance to run
// during long lists (notably the per-point row identities).
fn yield_between_batches(py: Python<'_>, index: usize) {
    if index != 0 && index.is_multiple_of(PYTHON_SEQUENCE_BATCH) {
        // An immediate reacquire can starve threads that poll on a timer.
        py.detach(|| std::thread::sleep(std::time::Duration::from_micros(50)));
    }
}

/// Immutable full-resolution inspection sequence; metadata is made on demand.
#[pyclass(frozen, module = "carbonplot_native")]
pub(crate) struct CarbonPlotPoints {
    points: carbonplot_core::layout::points::OwnedPoints,
}
impl CarbonPlotPoints {
    pub(crate) fn from_ordered_line(entry: &Value, line: &[[f64; 2]]) -> Self {
        Self {
            points: carbonplot_core::layout::points::OwnedPoints::from_ordered_line(entry, line),
        }
    }

    pub(crate) fn from_xyz_entry(entry: &Value) -> Self {
        Self {
            points: carbonplot_core::layout::points::OwnedPoints::from_xyz_entry(entry),
        }
    }

    pub(crate) fn from_xyz_samples(samples: &carbonplot_core::layout::points::XyzSamples) -> Self {
        Self {
            points: carbonplot_core::layout::points::OwnedPoints::from_xyz_samples(samples),
        }
    }

    pub(crate) fn xyz(
        &self,
    ) -> Option<std::sync::Arc<[carbonplot_core::layout::points::IndexedXyz]>> {
        self.points.xyz()
    }

    pub(crate) fn from_entry(entry: &Value) -> Self {
        Self {
            points: carbonplot_core::layout::points::OwnedPoints::from_entry(entry),
        }
    }
    fn point(&self, py: Python<'_>, index: usize) -> PyResult<Py<PyAny>> {
        to_python(py, &self.points.get(index).expect("validated point index"))
    }
}
#[pymethods]
impl CarbonPlotPoints {
    fn __len__(&self) -> usize {
        self.points.len()
    }
    fn __getitem__(&self, py: Python<'_>, index: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        use pyo3::types::PySliceMethods;
        if let Ok(slice) = index.cast::<pyo3::types::PySlice>() {
            let slice = slice.indices(self.points.len() as isize)?;
            let result = PyList::empty(py);
            for offset in 0..slice.slicelength {
                result.append(
                    self.point(py, (slice.start + offset as isize * slice.step) as usize)?,
                )?;
            }
            return Ok(result.into_any().unbind());
        }
        let index: isize = index.extract()?;
        let index = if index < 0 {
            self.points.len() as isize + index
        } else {
            index
        };
        if index < 0 || index as usize >= self.points.len() {
            return Err(pyo3::exceptions::PyIndexError::new_err(
                "Point index out of range",
            ));
        }
        self.point(py, index as usize)
    }
}

pub(crate) fn attach_points(
    py: Python<'_>,
    output: &Py<PyAny>,
    points: &[Py<CarbonPlotPoints>],
) -> PyResult<()> {
    let series = output
        .bind(py)
        .get_item("result")?
        .get_item("analysis")?
        .get_item("series")?;
    for (index, points) in points.iter().enumerate() {
        series
            .get_item(index)?
            .set_item("points", points.bind(py))?;
    }
    Ok(())
}

pub(crate) fn from_python(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    convert(value, 0, None)
}

const PLAN_BATCH: usize = 2048;

pub(crate) fn from_plan_python(
    value: &Bound<'_, PyAny>,
    check: Option<&Bound<'_, PyAny>>,
) -> PyResult<Value> {
    convert(value, 0, check)
}

pub(crate) fn axis_plan_input(
    payload: &Bound<'_, PyDict>,
    horizontal: bool,
    vertical: bool,
    check: Option<&Bound<'_, PyAny>>,
) -> PyResult<Value> {
    let mut request = Map::with_capacity(payload.len());
    for (key, value) in payload.iter() {
        let key: String = key.extract()?;
        if key != "series" {
            request.insert(key, from_plan_python(&value, check)?);
            continue;
        }
        let mut series = Vec::new();
        for entry in value.try_iter()? {
            let entry = entry?;
            let entry = entry.cast::<PyDict>()?;
            let mut sample = Map::with_capacity(entry.len());
            for (key, field) in entry.iter() {
                let key: String = key.extract()?;
                let field = if key == "points" {
                    axis_plan_samples(&field, horizontal, vertical, check)?
                } else {
                    from_plan_python(&field, check)?
                };
                sample.insert(key, field);
            }
            series.push(Value::Object(sample));
        }
        request.insert(key, Value::Array(series));
    }
    Ok(Value::Object(request))
}

fn axis_plan_samples(
    records: &Bound<'_, PyAny>,
    horizontal: bool,
    vertical: bool,
    check: Option<&Bound<'_, PyAny>>,
) -> PyResult<Value> {
    let py = records.py();
    let mut result = Vec::new();
    if let Ok(native) = records.cast::<CarbonPlotPoints>() {
        let owned = &native.get().points;
        result.reserve(owned.len());
        for first in (0..owned.len()).step_by(PLAN_BATCH) {
            if let Some(check) = check {
                check.call0()?;
            }
            py.detach(|| {
                result.extend((first..(first + PLAN_BATCH).min(owned.len())).map(|index| {
                    let (column, [x, y]) =
                        owned.axis_point(index).expect("validated axis point index");
                    serde_json::json!({"x": x, "y": y, "col_index": column})
                }));
            });
        }
    } else {
        let mut records = records.try_iter()?;
        loop {
            let batch = PyList::empty(py);
            for record in records.by_ref().take(PLAN_BATCH) {
                batch.append(record?)?;
            }
            if batch.is_empty() {
                break;
            }
            if let Some(check) = check {
                check.call0()?;
            }
            let samples = _carbon_plot_axis_plan_points(batch.as_any(), horizontal, vertical)?;
            for sample in samples.iter() {
                result.push(from_python(&sample)?);
            }
        }
    }
    Ok(Value::Array(result))
}

fn finite_axis_number(value: Option<Bound<'_, PyAny>>) -> PyResult<Option<f64>> {
    let Some(value) = value.filter(|value| {
        value.is_exact_instance_of::<PyFloat>() || value.is_exact_instance_of::<PyInt>()
    }) else {
        return Ok(None);
    };
    let number: f64 = value.extract()?;
    Ok(number.is_finite().then_some(number))
}

#[pyfunction]
pub(crate) fn _carbon_plot_linear_axis_inputs<'py>(
    py: Python<'py>,
    series: Vec<(Bound<'py, PyDict>, Bound<'py, PyAny>)>,
    positions: &Bound<'py, PyAny>,
    check_cancelled: &Bound<'py, PyAny>,
) -> PyResult<(Bound<'py, PyList>, Option<[f64; 2]>)> {
    use carbonplot_core::axes::LinearAxisExtrema;

    const BATCH: usize = 4096;
    let result = PyList::empty(py);
    let [x_key, y_key, low_key, high_key] =
        ["x", "y", "err_low", "err_high"].map(|key| PyString::intern(py, key));
    let mut has_x = false;
    for (entry, records) in series {
        if !entry.as_any().get_item("enabled")?.is_truthy()? {
            continue;
        }
        let mut extrema = LinearAxisExtrema::default();
        if let Ok(native) = records.cast::<CarbonPlotPoints>() {
            let points = &native.get().points;
            for first in (0..points.len()).step_by(BATCH) {
                check_cancelled.call0()?;
                py.detach(|| {
                    for index in first..(first + BATCH).min(points.len()) {
                        let (_, [x, y]) = points
                            .axis_point(index)
                            .expect("validated axis point index");
                        extrema.add_point(Some(x), y, [None; 2]);
                    }
                });
            }
        } else {
            for (index, record) in records.try_iter()?.enumerate() {
                let record = record?;
                if index % BATCH == 0 {
                    check_cancelled.call0()?;
                }
                let mapping = record.cast_exact::<PyDict>().ok();
                let get = |key: &Bound<'py, PyString>| match mapping {
                    Some(mapping) => mapping.get_item(key),
                    None => record.call_method1("get", (key,)).map(Some),
                };
                if let Some(y) = finite_axis_number(get(&y_key)?)? {
                    let low = finite_axis_number(get(&low_key)?)?;
                    let high = finite_axis_number(get(&high_key)?)?;
                    extrema.add_point(finite_axis_number(get(&x_key)?)?, y, [low, high]);
                }
            }
        }
        let bounds = PyList::empty(py);
        has_x |= extrema.x.is_some();
        if let Some(ys) = extrema.y {
            for (index, y) in ys.into_iter().enumerate() {
                let point = PyDict::new(py);
                point.set_item(&x_key, extrema.x.map(|xs| xs[index]))?;
                point.set_item(&y_key, y)?;
                bounds.append(point)?;
            }
        }
        let entry = entry.copy()?;
        entry.set_item("points", bounds)?;
        result.append(entry)?;
    }
    let mut fallback = LinearAxisExtrema::default();
    if !has_x {
        for position in positions.try_iter()? {
            fallback.add_x(finite_axis_number(Some(position?))?);
        }
    }
    Ok((result, fallback.x))
}

#[pyfunction]
pub(crate) fn _carbon_plot_axis_plan_points<'py>(
    points: &Bound<'py, PyAny>,
    horizontal: bool,
    vertical: bool,
) -> PyResult<Bound<'py, PyList>> {
    let py = points.py();
    let result = PyList::empty(py);
    let [x_key, y_key, col_key, low_key, high_key, x_low_key, x_high_key] = [
        "x",
        "y",
        "col_index",
        "err_low",
        "err_high",
        "x_err_low",
        "x_err_high",
    ]
    .map(|key| PyString::intern(py, key));
    let none = py.None().into_bound(py);
    if let Ok(native) = points.cast::<CarbonPlotPoints>() {
        let owned = &native.get().points;
        for index in 0..owned.len() {
            yield_between_batches(py, index);
            let (column, [x, y]) = owned.axis_point(index).expect("validated point index");
            let sample = PyDict::new(py);
            sample.set_item(&x_key, x.is_finite().then_some(x))?;
            sample.set_item(&y_key, y.is_finite().then_some(y))?;
            sample.set_item(&col_key, column)?;
            sample.set_item(&low_key, &none)?;
            sample.set_item(&high_key, &none)?;
            result.append(sample)?;
        }
        return Ok(result);
    }
    let integer = py.get_type::<PyInt>();
    for (index, point) in points.try_iter()?.enumerate() {
        yield_between_batches(py, index);
        let point = point?;
        let sample = PyDict::new(py);
        if let Ok(record) = point.cast_exact::<PyDict>() {
            for key in [&x_key, &y_key] {
                sample.set_item(key, record.get_item(key)?.as_ref().unwrap_or(&none))?;
            }
            match record.get_item(&col_key)? {
                Some(column) if column.is_exact_instance_of::<PyInt>() => {
                    sample.set_item(&col_key, column)?;
                }
                Some(column) => sample.set_item(&col_key, integer.call1((column,))?)?,
                None => sample.set_item(&col_key, 0)?,
            }
            for key in [&low_key, &high_key] {
                let value = if vertical {
                    record.get_item(key)?
                } else {
                    None
                };
                sample.set_item(key, value.as_ref().unwrap_or(&none))?;
            }
            if horizontal {
                if let (Some(low), Some(high)) =
                    (record.get_item(&x_low_key)?, record.get_item(&x_high_key)?)
                {
                    sample.set_item(&x_low_key, low)?;
                    sample.set_item(&x_high_key, high)?;
                }
            }
            result.append(sample)?;
            continue;
        }
        for key in ["x", "y"] {
            sample.set_item(key, point.call_method1("get", (key,))?)?;
        }
        let column = point.call_method1("get", ("col_index", 0))?;
        sample.set_item("col_index", integer.call1((column,))?)?;
        for key in ["err_low", "err_high"] {
            if vertical {
                sample.set_item(key, point.call_method1("get", (key,))?)?;
            } else {
                sample.set_item(key, py.None())?;
            }
        }
        if horizontal && point.contains("x_err_low")? && point.contains("x_err_high")? {
            for key in ["x_err_low", "x_err_high"] {
                sample.set_item(key, point.get_item(key)?)?;
            }
        }
        result.append(sample)?;
    }
    Ok(result)
}

/// Legacy workbook documents can contain integer keys inside host metadata.
pub(crate) fn from_compatible_document(value: &Bound<'_, PyAny>) -> PyResult<Value> {
    if let Ok(document) = from_python(value) {
        return Ok(document);
    }
    let json = value.py().import("json")?.call_method1("dumps", (value,))?;
    let json = json.cast::<PyString>()?.to_str()?;
    serde_json::from_str(json).map_err(crate::value_error)
}

fn scan_number(value: Option<Bound<'_, PyAny>>) -> PyResult<f64> {
    let Some(value) = value.filter(|item| !item.is_none()) else {
        return Ok(f64::NAN);
    };
    value
        .extract()
        .or_else(|_| value.py().get_type::<PyFloat>().call1((value,))?.extract())
}

fn scan_coordinates(points: &Bound<'_, PyAny>) -> PyResult<(Vec<f64>, Vec<f64>)> {
    let py = points.py();
    if let Ok(native) = points.cast::<CarbonPlotPoints>() {
        let owned = &native.get().points;
        return Ok(py.detach(|| owned.scan_coordinates()));
    }
    let length = points.len()?;
    let mut x = Vec::with_capacity(length);
    let mut y = Vec::with_capacity(length);
    for (index, point) in points.try_iter()?.take(length).enumerate() {
        yield_between_batches(py, index);
        let point = point?;
        let point = point.cast::<PyDict>()?;
        let horizontal = match point.get_item("x")? {
            Some(value) if !value.is_none() => scan_number(Some(value))?,
            _ => match point.get_item("col_index")? {
                Some(value) => scan_number(Some(value))?,
                None => 0.,
            },
        };
        x.push(horizontal);
        y.push(scan_number(point.get_item("y")?)?);
    }
    if x.len() != length {
        return Err(PyValueError::new_err("Incomplete CarbonPlot Scan series"));
    }
    Ok((x, y))
}

pub(crate) fn scan_series_candidates<'py>(
    series: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    let py = series.py();
    let mut candidates = Vec::new();
    for entry in series.try_iter()? {
        let entry = entry?;
        let entry = entry.cast::<PyDict>()?;
        if let Some(enabled) = entry.get_item("enabled")? {
            if !enabled.is_truthy()? {
                continue;
            }
        }
        let (x, y) = match entry.get_item("points")? {
            Some(points) => scan_coordinates(&points)?,
            None => (Vec::new(), Vec::new()),
        };
        let x = x.into_pyarray(py);
        let y = y.into_pyarray(py);
        x.call_method1("setflags", (false,))?;
        y.call_method1("setflags", (false,))?;
        let name = entry
            .get_item("name")?
            .unwrap_or_else(|| PyString::new(py, "").into_any());
        candidates.push((x, y, name));
    }
    PyTuple::new(py, candidates)
}

/// Separate full-resolution NumPy XYZ coordinates from small scene metadata.
pub(crate) fn retained_xyz(
    value: &Bound<'_, PyAny>,
) -> PyResult<Option<(Value, Vec<carbonplot_core::layout::points::XyzSamples>)>> {
    use carbonplot_core::layout::points::XyzSamples;

    let Ok(payload) = value.cast::<PyDict>() else {
        return Ok(None);
    };
    let Some(retain) = payload.get_item("retain_xyz")? else {
        return Ok(None);
    };
    if !retain.is_instance_of::<PyBool>() || !retain.extract::<bool>()? {
        return Ok(None);
    }
    let Some(entries) = payload.get_item("entries")? else {
        return Ok(None);
    };
    let Ok(entries) = entries.cast::<PyList>() else {
        return Ok(None);
    };
    if entries.is_empty() {
        return Ok(None);
    }

    let mut sources = Vec::with_capacity(entries.len());
    let mut metadata_entries = Vec::with_capacity(entries.len());
    for entry in entries.iter() {
        let Ok(entry) = entry.cast::<PyDict>() else {
            return Ok(None);
        };
        let (Some(x), Some(y), Some(z)) = (
            entry.get_item("x")?,
            entry.get_item("y")?,
            entry.get_item("z")?,
        ) else {
            return Ok(None);
        };
        let (Ok(x), Ok(y), Ok(z)) = (
            x.extract::<PyReadonlyArray1<'_, f64>>(),
            y.extract::<PyReadonlyArray1<'_, f64>>(),
            z.extract::<PyReadonlyArray1<'_, f64>>(),
        ) else {
            return Ok(None);
        };
        if !x.is_aligned()
            || !y.is_aligned()
            || !z.is_aligned()
            || x.len() != y.len()
            || x.len() != z.len()
        {
            return Ok(None);
        }
        let (x, y, z) = (x.as_array(), y.as_array(), z.as_array());
        // Keep the NumPy borrows attached. The scene only receives owned Rust data.
        sources.push(XyzSamples::from_rows(
            x.iter()
                .zip(y.iter())
                .zip(z.iter())
                .map(|((&x, &y), &z)| Some([x, y, z])),
        ));
        let metadata = entry.copy()?;
        for key in ["x", "y", "z"] {
            metadata.del_item(key)?;
        }
        metadata_entries.push(from_python(metadata.as_any())?);
    }
    let metadata = payload.copy()?;
    metadata.del_item("entries")?;
    let mut request = from_python(metadata.as_any())?;
    if request["config"]["plot_type"] == 11 {
        return Ok(None);
    }
    request["entries"] = Value::Array(metadata_entries);
    Ok(Some((request, sources)))
}

/// Preserve the generic JSON contract for statistical, transformed, gapped
/// and noncontiguous data. Dense ordered lines can keep typed coordinates.
pub(crate) fn ordered_line(value: &Bound<'_, PyAny>) -> PyResult<Option<(Value, Vec<[f64; 2]>)>> {
    let Ok(payload) = value.cast::<PyDict>() else {
        return Ok(None);
    };
    let (Some(entries), Some(config)) = (payload.get_item("entries")?, payload.get_item("config")?)
    else {
        return Ok(None);
    };
    let Ok(entries) = entries.cast::<PyList>() else {
        return Ok(None);
    };
    if entries.len() != 1 {
        return Ok(None);
    }
    let entry = entries.get_item(0)?;
    let Ok(entry) = entry.cast::<PyDict>() else {
        return Ok(None);
    };
    let (Some(x), Some(y)) = (entry.get_item("x")?, entry.get_item("y")?) else {
        return Ok(None);
    };
    let (Ok(x), Ok(y)) = (
        x.extract::<PyReadonlyArray1<'_, f64>>(),
        y.extract::<PyReadonlyArray1<'_, f64>>(),
    ) else {
        return Ok(None);
    };
    let (Ok(x), Ok(y)) = (x.as_slice(), y.as_slice()) else {
        return Ok(None);
    };
    if x.len() < OWNED_ARRAY_THRESHOLD || x.len() != y.len() {
        return Ok(None);
    }
    let config = from_python(&config)?;
    if config["plot_type"] != 0
        || config["error_bars_enabled"] == true
        || config["carbon_view_transform"]
            .as_object()
            .is_some_and(|t| !t.is_empty())
    {
        return Ok(None);
    }
    let metadata = entry.copy()?;
    metadata.del_item("x")?;
    metadata.del_item("y")?;
    let metadata_value = from_python(metadata.as_any())?;
    if !metadata_value["z"].is_null()
        || metadata_value["force_error_bars"] == true
        || !matches!(metadata_value["kind"].as_str(), None | Some("series"))
        || !matches!(
            metadata_value["style"]["marker"]["shape"].as_str(),
            None | Some("none")
        )
    {
        return Ok(None);
    }
    // Copy while attached so no detached code reads mutable NumPy memory.
    let points: Vec<_> = x.iter().zip(y).map(|(&x, &y)| [x, y]).collect();
    let points = value.py().detach(move || {
        let ordered = points.windows(2).all(|pair| pair[0][0] < pair[1][0]);
        let finite = points.iter().all(|[x, y]| x.is_finite() && y.is_finite());
        (ordered && finite).then_some(points)
    });
    if let Some(points) = points {
        let metadata_payload = payload.copy()?;
        metadata_payload.del_item("entries")?;
        let mut request = from_python(metadata_payload.as_any())?;
        request["entries"] = Value::Array(vec![metadata_value]);
        Ok(Some((request, points)))
    } else {
        Ok(None)
    }
}

/// Hash every logical array value without allocating one JSON number per cell.
/// Mutable arrays are checked by contents, never pointer identity alone.
pub(crate) fn fingerprint(value: &Bound<'_, PyAny>) -> PyResult<[u8; 32]> {
    use sha2::{Digest, Sha256};
    fn hash_floats(numbers: impl IntoIterator<Item = f64>, hash: &mut Sha256) {
        let mut buffer = Vec::with_capacity(8192);
        for number in numbers {
            buffer.extend_from_slice(&number.to_bits().to_le_bytes());
            if buffer.len() == 8192 {
                hash.update(&buffer);
                buffer.clear();
            }
        }
        hash.update(&buffer);
    }

    fn visit(value: &Bound<'_, PyAny>, hash: &mut Sha256, depth: usize) -> PyResult<()> {
        if depth > 120 {
            return Err(PyValueError::new_err(
                "CarbonPlot input nesting limit exceeded",
            ));
        }
        if let Ok(text) = value.cast::<PyString>() {
            let text = text.to_str()?;
            hash.update(b"string");
            hash.update((text.len() as u64).to_le_bytes());
            hash.update(text.as_bytes());
        } else if let Ok(dict) = value.cast::<PyDict>() {
            hash.update(b"dict");
            hash.update((dict.len() as u64).to_le_bytes());
            for (key, value) in dict.iter() {
                visit(&key, hash, depth + 1)?;
                visit(&value, hash, depth + 1)?;
            }
        } else if let Ok(list) = value.cast::<PyList>() {
            hash.update(b"list");
            hash.update((list.len() as u64).to_le_bytes());
            for (index, value) in list.iter().enumerate() {
                yield_between_batches(value.py(), index);
                visit(&value, hash, depth + 1)?;
            }
        } else if let Ok(tuple) = value.cast::<PyTuple>() {
            hash.update(b"tuple");
            hash.update((tuple.len() as u64).to_le_bytes());
            for (index, value) in tuple.iter().enumerate() {
                yield_between_batches(value.py(), index);
                visit(&value, hash, depth + 1)?;
            }
        } else if let Ok(array) = value.extract::<PyReadonlyArray1<'_, f64>>() {
            if !array.is_aligned() {
                return visit(&value.call_method0("copy")?, hash, depth + 1);
            }
            let view = array.as_array();
            hash.update(b"array-f64");
            hash.update((view.len() as u64).to_le_bytes());
            if view.len() >= OWNED_ARRAY_THRESHOLD {
                let numbers: Vec<_> = view.iter().copied().collect();
                value.py().detach(|| hash_floats(numbers, hash));
            } else {
                hash_floats(view.iter().copied(), hash);
            }
        } else {
            let encoded = from_python(value)?.to_string();
            hash.update(b"scalar");
            hash.update((encoded.len() as u64).to_le_bytes());
            hash.update(encoded.as_bytes());
        }
        Ok(())
    }
    let mut hash = Sha256::new();
    visit(value, &mut hash, 0)?;
    Ok(hash.finalize().into())
}
fn convert(
    value: &Bound<'_, PyAny>,
    depth: usize,
    check: Option<&Bound<'_, PyAny>>,
) -> PyResult<Value> {
    if depth > 120 {
        return Err(PyValueError::new_err(
            "CarbonPlot input nesting limit exceeded",
        ));
    }
    if value.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(text) = value.cast::<PyString>() {
        return Ok(Value::String(text.to_str()?.into()));
    }
    if value.is_instance_of::<PyBool>() {
        return Ok(Value::Bool(value.extract()?));
    }
    if value.is_instance_of::<PyInt>() {
        if value.is_exact_instance_of::<PyInt>() {
            if let Ok(number) = value.extract::<i64>() {
                return Ok(Value::from(number));
            }
            if let Ok(number) = value.extract::<u64>() {
                return Ok(Value::from(number));
            }
        }
        return serde_json::from_str(&value.str()?.to_str()?)
            .map_err(|e| PyValueError::new_err(e.to_string()));
    }
    if value.is_instance_of::<PyFloat>() {
        let number: f64 = value.extract()?;
        if !number.is_finite() {
            return Err(PyValueError::new_err("Nonfinite CarbonPlot metadata"));
        }
        return Ok(Value::from(number));
    }
    if let Ok(array) = value.extract::<PyReadonlyArray1<'_, f64>>() {
        // ndarray views require aligned f64 references. NumPy can legitimately
        // expose unaligned buffers; copy those before creating a Rust view.
        if !array.is_aligned() {
            return convert(&value.call_method0("copy")?, depth + 1, check);
        }
        let view = array.as_array();
        let numbers = if view.len() >= OWNED_ARRAY_THRESHOLD {
            let owned: Vec<_> = view.iter().copied().collect();
            value.py().detach(|| json_floats(owned))
        } else {
            json_floats(view.iter().copied())
        };
        return Ok(Value::Array(numbers));
    }
    if let Ok(mapping) = value.cast::<PyDict>() {
        let mut output = Map::with_capacity(mapping.len());
        for (key, item) in mapping.iter() {
            output.insert(key.extract()?, convert(&item, depth + 1, check)?);
        }
        return Ok(Value::Object(output));
    }
    if let Ok(native) = value.cast::<CarbonPlotPoints>() {
        let owned = &native.get().points;
        let mut output = Vec::with_capacity(owned.len());
        for first in (0..owned.len()).step_by(PLAN_BATCH) {
            if let Some(check) = check {
                check.call0()?;
            }
            value.py().detach(|| {
                output.extend(
                    (first..(first + PLAN_BATCH).min(owned.len()))
                        .filter_map(|index| owned.get(index)),
                );
            });
        }
        return Ok(Value::Array(output));
    }
    if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
        let long_sequence = value.len()? >= PLAN_BATCH;
        return Ok(Value::Array(
            value
                .try_iter()?
                .enumerate()
                .map(|(index, item)| {
                    if let Some(check) = check.filter(|_| long_sequence && index % PLAN_BATCH == 0)
                    {
                        check.call0()?;
                    } else {
                        yield_between_batches(value.py(), index);
                    }
                    convert(&item?, depth + 1, check)
                })
                .collect::<PyResult<_>>()?,
        ));
    }
    Err(PyValueError::new_err(
        "Unsupported CarbonPlot transport value",
    ))
}

fn json_floats(numbers: impl IntoIterator<Item = f64>) -> Vec<Value> {
    numbers
        .into_iter()
        .map(|number| {
            if number.is_finite() {
                Value::from(number)
            } else {
                Value::Null
            }
        })
        .collect()
}

pub(crate) fn to_python(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    restore(py, value, &mut HashMap::new(), false)
}
pub(crate) fn to_python_render(py: Python<'_>, value: &Value) -> PyResult<Py<PyAny>> {
    restore(
        py,
        value,
        &mut HashMap::new(),
        value["result"]["main_scene"]["native_points"] == true,
    )
}
fn restore(
    py: Python<'_>,
    value: &Value,
    keys: &mut HashMap<String, Py<PyString>>,
    render: bool,
) -> PyResult<Py<PyAny>> {
    Ok(match value {
        Value::Null => py.None(),
        Value::Bool(v) => v.into_pyobject(py)?.to_owned().into_any().unbind(),
        Value::String(v) => v.into_pyobject(py)?.into_any().unbind(),
        Value::Number(v) => {
            if v.as_str().bytes().any(|b| matches!(b, b'.' | b'e' | b'E')) {
                v.as_f64()
                    .ok_or_else(|| PyValueError::new_err("Invalid snapshot float"))?
                    .into_pyobject(py)?
                    .into_any()
                    .unbind()
            } else if let Some(v) = v.as_i64() {
                v.into_pyobject(py)?.into_any().unbind()
            } else if let Some(v) = v.as_u64() {
                v.into_pyobject(py)?.into_any().unbind()
            } else {
                py.import("builtins")?
                    .getattr("int")?
                    .call1((v.as_str(),))?
                    .unbind()
            }
        }
        Value::Array(values) => {
            let output = PyList::empty(py);
            for item in values {
                output.append(restore(py, item, keys, render)?)?;
            }
            output.into_any().unbind()
        }
        Value::Object(values) => {
            let output = PyDict::new(py);
            for (key, item) in values {
                if !keys.contains_key(key) {
                    keys.insert(key.clone(), PyString::new(py, key).unbind());
                }
                let item = if render
                    && key == "points"
                    && values.contains_key("role")
                    && values.contains_key("series")
                {
                    PyList::empty(py).into_any().unbind()
                } else {
                    restore(py, item, keys, render)?
                };
                output.set_item(keys[key].bind(py), item)?;
            }
            output.into_any().unbind()
        }
    })
}
