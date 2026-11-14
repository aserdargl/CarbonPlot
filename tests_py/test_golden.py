# Source: Datenburg tests/test_carbon_plot_3d_raster_golden.py; import and fixture location adapted.
"""Pin CarbonPlot 3D raster output to bytes produced before the banded rasterizer."""
from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path

import pytest

import carbonplot_native as datenburg_accel

GOLDEN = json.loads((Path(__file__).resolve().parents[1] / "fixtures" / "carbon_plot_3d_raster_golden.json").read_text("utf-8"))["cases"]


def _matrix(n: int, steep: bool):
    if steep:
        return [[40.0 * math.sin(x * 0.45) * math.cos(y * 0.37) + 0.02 * x for x in range(n)] for y in range(n)]
    return [[math.sin(x * 0.011) * math.cos(y * 0.017) * 4.0 + x * 0.0003 for x in range(n)] for y in range(n)]


@pytest.mark.parametrize("label", sorted(GOLDEN))
def test_raster_bytes_match_pre_banding_golden(label):
    n, kind, mode = label.split("-", 2)
    scene = datenburg_accel.CarbonPlotScene3D(
        json.dumps({"matrix": _matrix(int(n), kind == "steep"), "mode": "surface"}))
    scene.ensure_frame(scene.camera_json(), 760, 500, json.dumps({"mode": mode, "minor_grid": True}))
    assert hashlib.sha256(scene.raster_frame()).hexdigest() == GOLDEN[label]
