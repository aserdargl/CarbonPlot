use carbonplot_core::workbook::{graphcalc_column_labels, graphcalc_required_sheets};
use pyo3::{
    exceptions::PyKeyError,
    prelude::*,
    types::{PyDict, PyList},
};

fn required<'py>(mapping: &Bound<'py, PyDict>, key: &'static str) -> PyResult<Bound<'py, PyAny>> {
    mapping
        .get_item(key)?
        .ok_or_else(|| PyKeyError::new_err(key))
}

fn label(mapping: &Bound<'_, PyDict>, key: &str) -> PyResult<String> {
    match mapping.get_item(key)? {
        Some(value) if value.is_truthy()? => value.extract(),
        _ => Ok(String::new()),
    }
}

pub(super) fn links<'py>(
    py: Python<'py>,
    workbook_id: &Bound<'py, PyAny>,
    sheet_id: &Bound<'py, PyAny>,
    definitions: &Bound<'py, PyAny>,
    analysis: &Bound<'py, PyDict>,
    normalization: &Bound<'py, PyAny>,
    links: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyList>> {
    let result = PyList::empty(py);
    let Some(series) = analysis.get_item("series")? else {
        return Ok(result);
    };
    let mut definitions = definitions.try_iter()?;
    let mut series = series.try_iter()?;
    let proposed = PyList::empty(py);
    while let (Some(definition), Some(series)) = (definitions.next(), series.next()) {
        let definition = definition?;
        let series = series?;
        let series = series.cast::<PyDict>()?;
        if !required(series, "enabled")?.is_truthy()?
            || !required(series, "points")?.is_truthy()?
            || !required(analysis, "x_is_numeric")?.is_truthy()?
        {
            continue;
        }
        let binding = definition.cast::<PyDict>()?.copy()?;
        for key in ["x_sheet", "y_sheet"] {
            if !binding
                .get_item(key)?
                .unwrap_or_else(|| py.None().into_bound(py))
                .is_truthy()?
            {
                binding.set_item(key, sheet_id)?;
            }
        }
        let source = PyDict::new(py);
        source.set_item("workbook_id", workbook_id)?;
        source.set_item("binding", binding)?;
        source.set_item("normalization", normalization)?;
        match analysis.get_item("x_unit")? {
            Some(unit) => source.set_item("x_unit", unit)?,
            None => source.set_item("x_unit", "")?,
        }
        if links.contains(&source)? || proposed.contains(&source)? {
            continue;
        }
        let x = label(analysis, "suggested_x_label")?;
        let y = label(analysis, "suggested_y_label")?;
        let columns = graphcalc_column_labels(&x, &y);
        proposed.append(&source)?;
        result.append((source, series, columns))?;
    }
    Ok(result)
}

pub(super) fn sheet_plan(
    binding: &Bound<'_, PyDict>,
    sheet_cells: &Bound<'_, PyDict>,
    changes: &Bound<'_, PyAny>,
) -> PyResult<Option<Vec<String>>> {
    let pivot = binding
        .get_item("pivot")?
        .unwrap_or_else(|| binding.py().None().into_bound(binding.py()))
        .is_truthy()?;
    let y: String = required(binding, "y_sheet")?.extract()?;
    let x: String = if pivot {
        String::new()
    } else {
        required(binding, "x_sheet")?.extract()?
    };
    let required = graphcalc_required_sheets(&x, &y, pivot);
    if !changes.is_none() {
        let mut changed = false;
        for sheet in &required {
            if changes.contains(sheet)? {
                changed = true;
                break;
            }
        }
        if !changed {
            return Ok(None);
        }
    }
    for sheet in &required {
        if !sheet_cells.contains(sheet)? {
            return Ok(Some(Vec::new()));
        }
    }
    Ok(Some(required.into_iter().map(str::to_owned).collect()))
}
