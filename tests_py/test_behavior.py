import gc
import json
import math

import carbonplot_native as native
import numpy as np
import pytest

from test_transport import request


def test_lazy_sequence_errors_and_lifetime():
    payload = request(0, np.arange(7.), np.array([1., np.nan, 3., 4., np.inf, 6., 7.]))
    layout = native.CarbonPlotLayout()
    points = layout.main_plot_render_snapshot(payload)["result"]["analysis"]["series"][0]["points"]
    assert type(points).__name__ == "CarbonPlotPoints"
    assert type(points).__module__ == "carbonplot_native"
    assert [p["source_index"] for p in points] == [0, 2, 3, 5, 6]
    assert [p["source_index"] for p in points[::-2]] == [6, 3, 0]
    assert points[100:200] == []
    assert points[-1]["row_identity"] == "6"
    for index in (len(points), -len(points)-1):
        with pytest.raises(IndexError, match="^Point index out of range$"):
            points[index]
    with pytest.raises(ValueError, match="slice step cannot be zero"):
        points[::0]
    with pytest.raises(TypeError):
        points[1.5]
    with pytest.raises(AttributeError):
        points.changed = True
    repeated = layout.main_plot_render_snapshot(payload)["result"]["analysis"]["series"][0]["points"]
    assert repeated is points
    payload["entries"][0]["y"][:] = 42.
    del layout, payload, repeated
    gc.collect()
    first = points[0]
    first["y"] = 123.
    assert points[0]["y"] == 1.


def test_fingerprint_logical_values_bits_and_container_types():
    layout = native.CarbonPlotLayout()
    payload = request(0, np.arange(6.)[::2], np.array([-0., 1., 2.]))
    layout.main_plot_render_snapshot(payload)
    payload["entries"][0]["x"] = payload["entries"][0]["x"].copy()
    layout.main_plot_render_snapshot(payload)
    assert layout.main_transport_conversions == 1
    payload["entries"][0]["y"][0] = 0.
    layout.main_plot_render_snapshot(payload)
    assert layout.main_transport_conversions == 2
    payload["entries"][0]["y"][0] = np.nan
    layout.main_plot_render_snapshot(payload)
    assert layout.main_transport_conversions == 3
    payload["entries"][0]["y"].view(np.uint64)[0] = 0x7FF8000000000001
    layout.main_plot_render_snapshot(payload)
    assert layout.main_transport_conversions == 4
    payload["entries"][0]["x"] = tuple(payload["entries"][0]["x"].tolist())
    layout.main_plot_render_snapshot(payload)
    assert layout.main_transport_conversions == 5


@pytest.mark.parametrize("bad,message", [
    (float("nan"), "Nonfinite CarbonPlot metadata"),
    (float("inf"), "Nonfinite CarbonPlot metadata"),
    (np.zeros((2, 2)), "Unsupported CarbonPlot transport value"),
    (np.arange(3, dtype=np.float32), "Unsupported CarbonPlot transport value"),
    (object(), "Unsupported CarbonPlot transport value"),
])
def test_transport_errors(bad, message):
    payload = request(0)
    payload["metadata"] = bad
    with pytest.raises(ValueError, match=f"^{message}$"):
        native.CarbonPlotLayout().main_plot_snapshot(payload)


def test_depth_limit_and_arbitrary_precision_integer_transport():
    payload = request(0)
    nested = 0
    for _ in range(125):
        nested = [nested]
    payload["metadata"] = nested
    with pytest.raises(ValueError, match="^CarbonPlot input nesting limit exceeded$"):
        native.CarbonPlotLayout().main_plot_render_snapshot(payload)
    payload["metadata"] = 10**100
    native.CarbonPlotLayout().main_plot_snapshot(payload)


def test_replicate_and_affine_fit_expectations():
    layout = native.CarbonPlotLayout()
    def series(name, xs, ys):
        return dict(name=name, enabled=True, points=[dict(col_index=i, x=x, y=y) for i, (x, y) in enumerate(zip(xs, ys))])
    inputs = [series(f"P20-{i}", [300., 600., 900.], ys) for i, ys in enumerate(([500.,200.,80.],[530.,230.,95.],[560.,260.,110.]), 1)]
    for mode, error in (("sd",30.),("se",30./math.sqrt(3)),("ci95",4.302652729911275*30./math.sqrt(3))):
        result = json.loads(layout.science_plan_json(json.dumps(dict(x_is_numeric=True, replicate_mode=mode, series=inputs))))
        point = result["effective_series"][0]["points"][0]
        assert point["n"] == 3 and point["y"] == 530. and point["sd"] == 30.
        assert point["err"] == pytest.approx(error, rel=1e-6)
    kelvin = [300.,400.,500.,600.]
    values = [round(1.5e4 * math.exp(-25./(.008314462618*t)), 6) for t in kelvin]
    for unit, xs in (("K",kelvin),("°C",[t-273.15 for t in kelvin]),("°F",[(t-273.15)*9./5.+32. for t in kelvin])):
        result = json.loads(layout.science_plan_json(json.dumps(dict(x_is_numeric=True, x_unit=unit, fit_mode="arrhenius", series=[series("Diffusion",xs,values)]))))
        assert result["fits"][0]["r2"] > .9999
        assert result["fits"][0]["params"]["Ea_kJ_mol"] == pytest.approx(25., rel=1e-3)
