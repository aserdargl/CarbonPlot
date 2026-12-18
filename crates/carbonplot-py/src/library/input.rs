use carbonplot_core::library::{format_table_float, join_table_fields, trim_title};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    prelude::*,
    types::{PyFloat, PyInt, PyString, PyTuple},
};

fn is_cell_type_error(error: &PyErr, py: Python<'_>) -> bool {
    error.is_instance_of::<PyTypeError>(py) || error.is_instance_of::<PyValueError>(py)
}

fn text(cell: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(cell.str()?.to_str()?.to_owned())
}

fn cell_text(cell: &Bound<'_, PyAny>, is_missing: &Bound<'_, PyAny>) -> PyResult<String> {
    if cell.is_none() {
        return Ok(String::new());
    }
    if let Ok(s) = cell.cast_exact::<PyString>() {
        return Ok(trim_title(s.to_str()?).to_owned());
    }
    if let Ok(number) = cell.cast_exact::<PyFloat>() {
        return Ok(format_table_float(number.value()));
    }
    if cell.is_exact_instance_of::<PyInt>() {
        return text(cell);
    }

    let py = cell.py();
    match is_missing
        .call1((cell,))
        .and_then(|value| value.is_truthy())
    {
        Ok(true) => return Ok(String::new()),
        Err(error) if !is_cell_type_error(&error, py) => return Err(error),
        _ => {}
    }
    let mut value = cell.clone();
    if value.hasattr("item")? {
        match value.call_method0("item") {
            Ok(scalar) => value = scalar,
            Err(error) if !is_cell_type_error(&error, py) => return Err(error),
            _ => {}
        }
    }
    if value.is_instance_of::<PyInt>() {
        return text(&value);
    }
    if let Ok(number) = value.cast::<PyFloat>() {
        return Ok(format_table_float(number.value()));
    }
    Ok(trim_title(value.str()?.to_str()?).to_owned())
}

fn field_label(value: &Bound<'_, PyAny>, is_missing: &Bound<'_, PyAny>) -> PyResult<String> {
    if let Ok(parts) = value.cast::<PyTuple>() {
        let labels = parts
            .iter()
            .map(|part| cell_text(&part, is_missing))
            .collect::<PyResult<Vec<_>>>()?;
        Ok(join_table_fields(labels))
    } else {
        cell_text(value, is_missing)
    }
}

#[pyfunction]
#[pyo3(signature=(columns, rows, row_index, index_names, is_missing))]
pub(crate) fn _carbon_plot_matrix_cells(
    columns: &Bound<'_, PyAny>,
    rows: &Bound<'_, PyAny>,
    row_index: Option<&Bound<'_, PyAny>>,
    index_names: &Bound<'_, PyAny>,
    is_missing: &Bound<'_, PyAny>,
) -> PyResult<Vec<Vec<String>>> {
    let columns = columns.try_iter()?.collect::<PyResult<Vec<_>>>()?;
    let mut matrix = Vec::new();
    let rows = rows.try_iter()?;
    if let Some(index) = row_index {
        let names = index_names
            .try_iter()?
            .filter_map(|name| match name {
                Ok(name) if name.is_none() => None,
                other => Some(other.and_then(|name| text(&name))),
            })
            .collect::<PyResult<Vec<_>>>()?;
        let mut header = vec![names.join(" / ")];
        for column in &columns {
            header.push(field_label(column, is_missing)?);
        }
        matrix.push(header);
        for (identity, row) in index.try_iter()?.zip(rows) {
            let mut cells = vec![field_label(&identity?, is_missing)?];
            for cell in row?.try_iter()? {
                cells.push(cell_text(&cell?, is_missing)?);
            }
            matrix.push(cells);
        }
        return Ok(matrix);
    }
    let mut named_headers = false;
    for (index, column) in columns.iter().enumerate() {
        if !column.eq(index)? {
            named_headers = true;
            break;
        }
    }
    if named_headers {
        let mut header = Vec::with_capacity(columns.len());
        for column in &columns {
            let value = if column.str()?.to_str()?.starts_with("Unnamed:") {
                String::new()
            } else {
                cell_text(column, is_missing)?
            };
            header.push(value);
        }
        matrix.push(header);
    }
    for row in rows {
        let cells = row?
            .try_iter()?
            .map(|cell| cell_text(&cell?, is_missing))
            .collect::<PyResult<Vec<_>>>()?;
        matrix.push(cells);
    }
    Ok(matrix)
}
