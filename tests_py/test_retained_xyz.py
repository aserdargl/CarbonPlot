"""Exercise the existing rendering entry point with typed XYZ coordinates."""

import copy
import json

import carbonplot_native as native
import numpy as np
import pytest


def _snapshot(result):
    for series in result["result"]["analysis"]["series"]:
        series["points"] = list(series["points"])
    return result


def _request(mode, rows):
    x, y, z = np.asarray(rows, dtype=np.float64).T
    return {
        "retain_xyz": True,
        "config": {
            "plot_type": mode,
            "grid_visible": True,
            "_carbon_axis_state": {"y_padding": [5, 15]},
        },
        "axis_limits": {"z": [-4, 4]},
        "entries": [
            {"id": "a", "name": "First", "x": x, "y": y, "z": z, "style": {"color": "#336699"}},
            {"id": "b", "name": "Second", "x": x[::-1], "y": y[::-1], "z": z[::-1], "style": {}},
        ],
    }


def _list_request(request):
    result = copy.deepcopy(request)
    for entry in result["entries"]:
        for axis in "xyz":
            entry[axis] = [float(v) if np.isfinite(v) else None for v in entry[axis]]
    return result


@pytest.mark.parametrize("mode", [0, 1, 2, 12])
@pytest.mark.parametrize("gap", [False, True])
def test_retained_numpy_matches_json_render_view_and_style(mode, gap):
    rows = [(-2, -1, 1), (2, -1, 2), (-2, 3, -2), (2, 3, 3)]
    if gap:
        rows[1] = (2, -1, np.nan)
    request = _request(mode, rows)
    json_request = _list_request(request)
    layout = native.CarbonPlotLayout()
    reference = native.CarbonPlotLayout()

    actual = layout.main_plot_render_snapshot(request)
    expected = reference.main_plot_render_snapshot(json_request)
    assert _snapshot(actual) == _snapshot(expected)
    source = actual["result"]["analysis"]["series"][0]["points"]
    assert [point["source_index"] for point in source] == ([0, 2, 3] if gap else [0, 1, 2, 3])
    assert actual["result"]["analysis"]["kpi"]["point_count"] == 2 * len(source)

    config = dict(request["config"], zero_origin_y=True)
    styles = [{"color": "#445566"}, {}]
    names = ["Renamed", "Renamed"]
    assert _snapshot(layout.main_plot_style(config, styles, names)) == _snapshot(
        reference.main_plot_style(config, styles, names)
    )
    camera = json.dumps([30, -25])
    assert json.loads(layout.main_plot_view_json(camera)) == json.loads(
        reference.main_plot_view_json(camera)
    )


def test_retained_numpy_tracks_source_edits_and_releases_previous_scene():
    request = _request(1, [(0, 1, 2), (1, 2, 3)])
    layout = native.CarbonPlotLayout()
    first = layout.main_plot_render_snapshot(request)["result"]["analysis"]["series"][0]["points"]
    request["entries"][0]["z"][0] = -2
    second = layout.main_plot_render_snapshot(request)["result"]["analysis"]["series"][0]["points"]
    assert first[0]["z"] == 2
    assert second[0]["z"] == -2

    request["entries"] = [{"id": "xy", "name": "XY", "x": [0, 1], "y": [3, 4]}]
    assert layout.main_plot_render_snapshot(request)["result"]["main_scene"]["kind"] == "cartesian"
    assert json.loads(layout.main_plot_view_json("[30, 25]"))["result"]["main_scene"]["kind"] == "cartesian"
