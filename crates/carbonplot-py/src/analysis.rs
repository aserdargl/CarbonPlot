use crate::{transport, value_error};
use carbonplot_core::analysis::{analyze_host_matrix, parse_clipboard_text};
use pyo3::prelude::*;
use pyo3::{
    exceptions::PyRuntimeError,
    types::{PyCFunction, PyDict, PyTuple},
};
use std::{collections::HashMap, sync::Arc};

type Grid = Vec<Vec<String>>;

#[pyclass(name = "_CarbonPlotMatrixInput", module = "carbonplot_native")]
pub(crate) struct MatrixInput {
    formula_factory: Option<Py<PyAny>>,
    evaluated: HashMap<Arc<Grid>, Grid>,
}

fn formula_cells(grid: &Grid) -> impl Iterator<Item = (usize, usize, &str)> {
    grid.iter().enumerate().flat_map(|(row, values)| {
        values
            .iter()
            .enumerate()
            .filter_map(move |(column, value)| {
                value
                    .starts_with('=')
                    .then_some((row, column, value.as_str()))
            })
    })
}

impl MatrixInput {
    fn evaluate_grid(&mut self, py: Python<'_>, grid: Grid) -> PyResult<Grid> {
        let formulas: Vec<_> = formula_cells(&grid).collect();
        if formulas.is_empty() {
            return Ok(grid);
        }
        if let Some(evaluated) = self.evaluated.get(&grid) {
            return Ok(evaluated.clone());
        }
        let Some(factory) = &self.formula_factory else {
            return Err(PyRuntimeError::new_err(
                "CarbonPlot spreadsheet formula engine was not injected.",
            ));
        };
        let evaluator = factory.bind(py).call0()?;
        evaluator.call_method1("restore", (formulas,))?;
        let grid = Arc::new(grid);
        let raw = Arc::clone(&grid);
        let read = PyCFunction::new_closure(
            py,
            Some(c"carbonplot_raw_cell"),
            None,
            move |args: &Bound<'_, PyTuple>,
                  _kwargs: Option<&Bound<'_, PyDict>>|
                  -> PyResult<String> {
                let (row, column): (usize, usize) = args.extract()?;
                Ok(raw
                    .get(row)
                    .and_then(|values| values.get(column))
                    .cloned()
                    .unwrap_or_default())
            },
        )?;
        let mut output = (*grid).clone();
        for (row, column, _) in formula_cells(&grid) {
            output[row][column] = evaluator
                .call_method1("evaluate", (row, column, &read))?
                .extract()?;
        }
        if self.evaluated.len() >= 8 {
            self.evaluated.clear();
        }
        self.evaluated.insert(grid, output.clone());
        Ok(output)
    }
}

#[pymethods]
impl MatrixInput {
    #[new]
    fn new(formula_factory: Option<Py<PyAny>>) -> Self {
        Self {
            formula_factory,
            evaluated: HashMap::new(),
        }
    }

    fn parse_text(&self, text: Option<&str>) -> Grid {
        parse_clipboard_text(text.unwrap_or_default())
    }

    fn evaluated_cells(&mut self, cells: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
        let grid: Grid = cells.extract()?;
        if formula_cells(&grid).next().is_none() {
            return Ok(cells.clone().unbind());
        }
        let py = cells.py();
        Ok(self
            .evaluate_grid(py, grid)?
            .into_pyobject(py)?
            .into_any()
            .unbind())
    }

    #[pyo3(signature=(cells, *, block_index=0, header_mode="auto", orientation="rows_as_series", x_mode="auto", normalization="raw", disabled_series=None, smooth_samples=56, lang="TR", selected_range=None, exclude_totals=true, manual_series=None, sheet_cells=None))]
    fn analyze(
        &mut self,
        py: Python<'_>,
        cells: Grid,
        block_index: i64,
        header_mode: &str,
        orientation: &str,
        x_mode: &str,
        normalization: &str,
        disabled_series: Option<Vec<String>>,
        smooth_samples: i64,
        lang: &str,
        selected_range: Option<&Bound<'_, PyAny>>,
        exclude_totals: bool,
        manual_series: Option<&Bound<'_, PyAny>>,
        sheet_cells: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Py<PyAny>> {
        let mut sheets = HashMap::new();
        if let Some(sheet_cells) = sheet_cells {
            for (key, grid) in sheet_cells {
                sheets.insert(key.extract()?, self.evaluate_grid(py, grid.extract()?)?);
            }
        }
        let cells = self.evaluate_grid(py, cells)?;
        let selected_range = selected_range
            .map(transport::from_compatible_document)
            .transpose()?;
        let manual_series = manual_series
            .map(transport::from_compatible_document)
            .transpose()?;
        let options = serde_json::json!({
            "block_index": block_index.max(0),
            "header_mode": header_mode,
            "orientation": orientation,
            "x_mode": x_mode,
            "normalization": normalization,
            "disabled_series": disabled_series.unwrap_or_default(),
            "smooth_samples": smooth_samples.max(16),
            "lang": lang,
            "selected_range": selected_range,
            "exclude_totals": exclude_totals,
            "manual_series": manual_series,
        });
        let result = py
            .detach(|| analyze_host_matrix(options, cells, sheets))
            .map_err(value_error)?;
        transport::to_python(py, &result)
    }

    fn __traverse__(
        &self,
        visit: pyo3::class::PyVisit<'_>,
    ) -> Result<(), pyo3::class::PyTraverseError> {
        visit.call(&self.formula_factory)
    }

    fn __clear__(&mut self) {
        self.formula_factory = None;
    }
}

#[pyfunction]
pub fn carbon_plot_analyze_json(request_json: &str) -> PyResult<String> {
    carbonplot_core::analysis::carbon_plot_analyze_json(request_json).map_err(value_error)
}
#[pyfunction]
pub fn carbon_plot_parse_text_json(text: &str) -> PyResult<String> {
    carbonplot_core::analysis::carbon_plot_parse_text_json(text).map_err(value_error)
}
