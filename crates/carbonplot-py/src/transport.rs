#![allow(clippy::needless_borrow)]
// Preserve the source transport expression.
// Adapted from Datenburg carbon_plot_transport.rs; only owned storage/module changed.
//! Owned native snapshots at the host boundary, without a JSON text round trip.
//! Public dict/list/scalar contents remain identical to the JSON API.
use numpy::{PyReadonlyArray1, PyUntypedArrayMethods};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyList, PyString, PyTuple},
};
use serde_json::{Map, Value};
use std::collections::HashMap;

const OWNED_ARRAY_THRESHOLD: usize = 100_000;
const PYTHON_SEQUENCE_BATCH: usize = 32_768;

// Python objects must be read with the GIL. Give the GUI a chance to run
// during long lists (notably the per-point row identities).
fn yield_between_batches(py: Python<'_>, index: usize) {
    if index != 0 && index % PYTHON_SEQUENCE_BATCH == 0 {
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
        Self { points: carbonplot_core::layout::points::OwnedPoints::from_xyz_entry(entry) }
    }

    pub(crate) fn xyz(&self) -> Option<std::sync::Arc<[carbonplot_core::layout::points::IndexedXyz]>> {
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
    convert(value, 0)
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
fn convert(value: &Bound<'_, PyAny>, depth: usize) -> PyResult<Value> {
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
            return convert(&value.call_method0("copy")?, depth + 1);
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
            output.insert(key.extract()?, convert(&item, depth + 1)?);
        }
        return Ok(Value::Object(output));
    }
    if value.is_instance_of::<PyList>() || value.is_instance_of::<PyTuple>() {
        return Ok(Value::Array(
            value
                .try_iter()?
                .enumerate()
                .map(|(index, item)| {
                    yield_between_batches(value.py(), index);
                    convert(&item?, depth + 1)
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
