use crate::value_error;
use carbonplot_core::navigation::{self, AxisGroupMember, AxisGroupState, AxisRanges, Bounds};
use carbonplot_core::{VIEW_TRANSFORM_MODES, VIEW_TRANSFORM_PLOT_TYPES};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyString, PyTuple};
use std::collections::HashMap;

type AxisGroupRecord = (
    Vec<Option<String>>,
    [f64; 2],
    Option<[f64; 2]>,
    Option<[f64; 2]>,
);
type AxisGroupPanel<'py> = (String, String, Option<String>, Bound<'py, PyDict>, bool);

#[pyfunction]
pub fn _carbon_plot_resolve_axis_groups(
    axis: &str,
    panels: Vec<AxisGroupPanel<'_>>,
    previous: HashMap<String, AxisGroupRecord>,
) -> PyResult<Vec<(String, Vec<String>, AxisGroupRecord)>> {
    let offset = match axis {
        "x" => 0,
        "y" => 2,
        _ => return Err(value_error("Invalid CarbonPlot axis")),
    };
    let mut members = Vec::new();
    for (key, group, view_identity, scene, empty) in panels {
        if group.is_empty()
            || !scene
                .get_item("kind")?
                .map(|kind| kind.eq("cartesian"))
                .transpose()?
                .unwrap_or(false)
            || scene
                .get_item("view_transform")?
                .map(|value| value.is_truthy())
                .transpose()?
                .unwrap_or(false)
        {
            continue;
        }
        let (automatic, manual) = if empty {
            (None, None)
        } else {
            let bounds: Bounds = scene.as_any().get_item("auto_bounds")?.extract()?;
            let mut manual = None;
            if let Some(limits) = scene.get_item("manual_limits")? {
                if limits.is_truthy()? {
                    let pair = limits.call_method1("get", (axis,))?;
                    if pair.is_truthy()? {
                        manual = Some(pair.extract()?);
                    }
                }
            }
            (Some([bounds[offset], bounds[offset + 1]]), manual)
        };
        members.push(AxisGroupMember {
            key,
            group,
            view_identity,
            automatic,
            manual,
        });
    }
    let previous = previous
        .into_iter()
        .map(|(name, (members, automatic, manual, viewport))| {
            (
                name,
                AxisGroupState {
                    members,
                    automatic,
                    manual,
                    viewport,
                },
            )
        })
        .collect();
    Ok(navigation::resolve_axis_groups(members, &previous)
        .into_iter()
        .map(|(group, keys, state)| {
            (
                group,
                keys,
                (state.members, state.automatic, state.manual, state.viewport),
            )
        })
        .collect())
}

#[pyfunction]
pub fn _carbon_plot_refresh_view_bounds(
    bounds: Bounds,
    scene: &Bound<'_, PyAny>,
    previous: &Bound<'_, PyAny>,
    current: &Bound<'_, PyAny>,
) -> PyResult<Bounds> {
    let empty = PyDict::new(previous.py());
    let old_limits = previous.call_method1("get", ("limits", &empty))?;
    let new_limits = current.call_method1("get", ("limits", &empty))?;
    let changed_x = old_limits
        .call_method1("get", ("x",))?
        .ne(new_limits.call_method1("get", ("x",))?)?;
    let new_y = new_limits.call_method1("get", ("y",))?;
    let mut changed_y = old_limits.call_method1("get", ("y",))?.ne(&new_y)?;
    if !new_y.is_truthy()? {
        changed_y |= previous
            .call_method1("get", ("y_padding",))?
            .ne(current.call_method1("get", ("y_padding",))?)?;
    }
    if !(changed_x || changed_y) {
        return Ok(bounds);
    }
    Ok(navigation::replace_axes(
        bounds,
        scene.get_item("bounds")?.extract()?,
        [changed_x, changed_y],
    ))
}

#[pyfunction]
pub fn _carbon_plot_linked_view_plan(
    defaults: Bounds,
    requested: Option<Bounds>,
    linked: [bool; 2],
) -> (Option<Bounds>, AxisRanges) {
    navigation::linked_view_plan(defaults, requested, linked)
}

#[pyfunction]
pub fn _carbon_plot_normalized_view_transform<'py>(
    py: Python<'py>,
    mapping: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    if mapping.cast::<PyDict>().is_err() {
        return Ok(result);
    }
    let enabled = PyBool::new(py, true);
    for flag in ["subtract_mean", "log_x", "log_y"] {
        let value = mapping.call_method1("get", (flag,))?;
        if value.is(&enabled) {
            result.set_item(flag, &value)?;
        }
    }
    let mode = mapping.call_method1("get", ("mode",))?;
    if PyTuple::new(py, VIEW_TRANSFORM_MODES)?.contains(&mode)? {
        result.set_item("mode", &mode)?;
    }
    Ok(result)
}

#[pyfunction]
pub fn _carbon_plot_supports_view_transform(
    py: Python<'_>,
    plot_type: &Bound<'_, PyAny>,
    entries: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    if !PyTuple::new(py, VIEW_TRANSFORM_PLOT_TYPES)?.contains(plot_type)? || !entries.is_truthy()? {
        return Ok(false);
    }
    let series = PyString::intern(py, "series");
    for entry in entries.try_iter()? {
        let entry = entry?;
        if !entry.call_method1("get", ("z",))?.is_none()
            || !entry.call_method1("get", ("kind", &series))?.eq(&series)?
            || entry
                .call_method1("get", ("force_error_bars",))?
                .is_truthy()?
            || !entry.call_method1("get", ("x_err",))?.is_none()
            || !entry.call_method1("get", ("y_err",))?.is_none()
        {
            return Ok(false);
        }
    }
    Ok(true)
}

#[pyfunction]
pub fn _carbon_plot_pan_bounds(
    domain: [f64; 4],
    delta: [f64; 2],
    size: [f64; 2],
    reverse: [bool; 2],
) -> [f64; 4] {
    carbonplot_core::navigation::pan_bounds(domain, delta, size, reverse)
}

#[pyfunction]
pub fn _carbon_plot_wheel_zoom_bounds(
    domain: [f64; 4],
    rect: [f64; 4],
    position: [f64; 2],
    reverse: [bool; 2],
    angle: i32,
    pixels: i32,
) -> Option<[f64; 4]> {
    carbonplot_core::navigation::wheel_zoom_bounds(domain, rect, position, reverse, angle, pixels)
}

#[pyfunction]
pub fn carbon_plot_box_zoom(
    projection_json: &str,
    corners: [[f64; 2]; 2],
) -> PyResult<Option<[f64; 4]>> {
    carbonplot_core::navigation::carbon_plot_box_zoom(projection_json, corners).map_err(value_error)
}
