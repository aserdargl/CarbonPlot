"""Read-only extension probe, executed with python -I in a separate process."""
import hashlib
import importlib.util
import inspect
import json
from pathlib import Path
import random
import sys

import numpy as np

path, name = sys.argv[1:3]
spec = importlib.util.spec_from_file_location(name, path)
native = importlib.util.module_from_spec(spec)
spec.loader.exec_module(native)
records = []


def normalize(value):
    if isinstance(value, float):
        return ["float", value.hex()]
    if isinstance(value, bytes):
        return ["bytes", len(value), hashlib.sha256(value).hexdigest()]
    if isinstance(value, np.ndarray):
        return ["ndarray", str(value.dtype), list(value.shape), normalize(value.tolist())]
    if isinstance(value, dict):
        return ["dict", [[k, normalize(v)] for k, v in value.items()]]
    if isinstance(value, (list, tuple)):
        return [type(value).__name__, [normalize(v) for v in value]]
    if type(value).__name__ == "CarbonPlotPoints":
        return ["CarbonPlotPoints", normalize(list(value))]
    return value


def call(label, function, *args, **kwargs):
    try:
        value = function(*args, **kwargs)
    except Exception as error:
        records.append([label, "error", type(error).__name__, str(error)])
    else:
        records.append([label, "ok", normalize(value)])
        return value


def encoded(value):
    return json.dumps(value, ensure_ascii=False, allow_nan=False)


contract = json.loads(Path(__file__).with_name("api_contract.json").read_text("utf-8"))
for owner, members in contract.items():
    target = native if owner == "Serbest fonksiyonlar" else getattr(native, owner)
    for member, entry in members.items():
        if entry["getter"] or member in {"main_plot_tiles", "main_plot_path", "main_plot_marker_picture"}:
            continue
        function = target if member == "__new__" else getattr(target, member)
        records.append(["signature", owner, member, str(inspect.signature(function))])

rng = random.Random(473)
for round_number in range(32):
    mode = round_number % 13
    xs = np.arange(24., dtype=float)[::2]
    ys = np.array([rng.uniform(-20, 80) for _ in range(24)])[::2]
    ys[3] = np.nan
    payload = dict(config=dict(plot_type=mode, grid_visible=True, zero_origin=True),
                   entries=[dict(id="source", name="Δ Source", x=xs, y=ys,
                                 indices=[str(i) for i in range(len(xs))],
                                 style=dict(color="#2563EB", width=2, style=1,
                                            marker=dict(shape="circle", count=3, size=7)))],
                   axis_powers=dict(x=0, y=0), axis_limits=dict(x=None, y=None),
                   title="Δ", empty_message="Empty", language="en")
    if mode == 7:
        payload["entries"][0].update(x_err=np.ones(12), y_err=np.ones(12))
    if mode == 12:
        payload["entries"][0]["z"] = np.arange(12., dtype=float)
    layout = native.CarbonPlotLayout()
    first = call("render", layout.main_plot_render_snapshot, payload)
    call("render_cached", layout.main_plot_render_snapshot, payload)
    call("conversions", lambda: layout.main_transport_conversions)
    ys[0] = rng.uniform(100, 120)
    changed = call("render_mutated", layout.main_plot_render_snapshot, payload)
    if changed is not None:
        call("style", layout.main_plot_style, payload["config"], changed["result"]["plot_edit"]["series"], names=["Renamed"])
        call("style_bad_names", layout.main_plot_style, payload["config"], changed["result"]["plot_edit"]["series"], names=[])
    call("view", layout.main_plot_view_json, "[-35,15]")
    for axis in ("x", "y"):
        call("grid", layout.main_plot_grid, axis, -20., 80., 760., 500.)
        call("tick", layout.main_plot_tick_label, .01, axis)
    call("markers", layout.main_plot_markers, 0, [0., 30., -20., 150.], [10., 20., 760., 500.])
    call("pick", layout.main_plot_pick, [0., 30., -20., 150.], [10., 20., 760., 500.], [10., 20.], 8.)
    for state in ({"width":760,"height":500,"dpr":1,"opaque":True}, {"width":0}):
        call("screen_key", layout.main_plot_screen_key, encoded(state))
        call("screen_data_key", layout.main_plot_screen_key, encoded(state), True)
    call("main_snapshot", layout.main_plot_snapshot, payload)
    for bad in ("{", "null", "{}"):
        call("main_json_error", layout.main_plot_snapshot_json, bad)
        call("analyze_error", native.carbon_plot_analyze_json, bad)
        call("scene_error", native.CarbonPlotScene3D, bad)
    cells = [["X", "A", "B"], ["1", "2", "3"], ["2", str(round_number), "4"]]
    call("analyze", native.carbon_plot_analyze_json, encoded(dict(cells=cells, orientation="columns_as_series")))
    call("parse", native.carbon_plot_parse_text_json, f"Δ\t{round_number}\n\"a\tb\"\t2\n")
    call("colors", native.carbon_plot_heatmap_colors, [[None, -0., 1., float("nan"), 10.]], [[0,255,10],[255,0,11]], [-1.,10.], bool(round_number % 2))
    call("cells", native.carbon_plot_heatmap_pick_cells, [10.,20.,500.,300.], [7,11], [rng.uniform(0,600),rng.uniform(0,400)])
    projection = encoded(dict(rect=[40.,20.,600.,400.], domain=[0.,10.,-30.,60.]))
    call("zoom", native.carbon_plot_box_zoom, projection, [[100.,100.],[400.,300.]])
    call("map", layout.coordinate_map_json, projection, "[[1,2],[3,4]]", False)
    call("legend", layout.legend_order, ["a","b","c"], ["c","a"], ["b"])
    call("legend_size", layout.legend_size, [1000.,1.],[300.,200.],[50.,40.])
    call("legend_drag", layout.legend_drag_delta, [12.,-14.], 1.5)
    call("legend_height", layout.legend_row_height, 13. + round_number)
    call("labels", layout.label_layout, [[10.,20.]], [(10.,20.,"a",20.),(10.,20.,"a",20.)], [0.,0.,300.,200.])
    for theme in ("sidebar","publication","unknown"):
        call("profile", layout.presentation_profile_json, theme)
    for method in (layout.axis_plan_json, layout.science_plan_json):
        call("plan", method, "{}")
        call("plan_bad_json", method, "{")
    for bad in ("{", "null", "{}"):
        call("layout_restore_error", layout.restore_json, bad)
    call("layout_enable", layout.set_enabled, True)
    call("layout_grid", layout.set_grid, 2, 2)
    call("layout_swap", layout.swap_panels, "plot1", "plot2")
    saved = call("layout_snapshot", layout.snapshot_json)
    call("layout_restore", layout.restore_json, saved)
    call("layout_grid_error", layout.set_rows, 0)
    workbook = native.CarbonPlotWorkbook()
    call("workbook_add", workbook.apply_json, encoded(dict(action="add", name="Data", cells=cells)))
    state = call("workbook_snapshot", workbook.snapshot_json)
    identity = json.loads(state)["document"]["active"]
    for lang in ("EN","TR","DE","unknown"):
        call("workbook_menu", workbook.sheet_tab_menu, identity, lang)
    call("workbook_ranges", workbook.range_highlights_json, "{}")
    for action in (dict(action="replace", cells=[["42"]]), dict(action="undo"), dict(action="redo")):
        call("workbook_action", workbook.apply_json, encoded(action))
    call("workbook_restore", workbook.restore_json, encoded(json.loads(state)["document"]))
    for bad in ("{", "null", "{}"):
        call("workbook_error", workbook.restore_json, bad)
    scene = native.CarbonPlotScene3D(encoded(dict(matrix=[[1.,2.,3.],[4.,None,6.],[7.,8.,9.]],mode="surface")))
    call("scene_stats", scene.statistics_json)
    call("scene_raster_unprepared", scene.raster_frame)
    camera = call("scene_camera", scene.camera_json)
    call("scene_frame", scene.frame_json, camera, 160, 100, encoded(dict(mode="surface_wire")), True)
    call("scene_raster", scene.raster_frame)
    call("scene_depth", lambda: scene.depth_ready)
    call("scene_pick", scene.pick_json, 80.,50.,10.)
    call("scene_nav", scene.navigate_json, "orbit", float(round_number), -10.)
    call("scene_gpu", native.carbon_plot_gpu3d_payload, scene, encoded(dict(mode="surface")))
    for bad in ("{", encoded(dict(mode="bad"))):
        call("gpu_error", native.carbon_plot_gpu3d_payload, scene, bad)
    call("scene_labels", scene.labels_json, '["Δ","Y","Z"]')
    call("scene_bad_nav", scene.navigate_json, "unknown", 0.,0.)

layout = native.CarbonPlotLayout()
for label in ("", "K", "kelvin", "Kelvin", "°C", "degC", "celsius", "℃", "°F", "degF", "Fahrenheit", "℉", "mK", "m", "deg", "dB", "bogus", "K/s", "K**1", "(K)"):
    points = [dict(x=x, y=y, col_index=i) for i, (x,y) in enumerate(zip([300.,400.,500.,600.], [1.,3.,6.,9.]))]
    request = dict(x_is_numeric=True, x_unit=label, fit_mode="arrhenius", series=[dict(name="A",enabled=True,points=points)])
    call("affine_science", layout.science_plan_json, encoded(request))
    request.update(top_x_mode="celsius_kelvin", x_bounds=[32.,212.], y_bounds=[0.,10.])
    call("affine_axes", layout.axis_plan_json, encoded(request))

for metadata in (float("inf"), float("nan"), np.zeros((2,2)), np.arange(3,dtype=np.float32), object()):
    call("metadata_error", layout.main_plot_snapshot, dict(metadata=metadata))
for method, arguments in (
    (native.carbon_plot_heatmap_pick_cells, ([0.,0.,10.,10.],[-1,2],[0.,0.])),
    (native.carbon_plot_heatmap_colors, ([[1.]],[[256,0,0]],[0.,1.],False)),
    (layout.set_grid, (-1,1)),
    (layout.scene_3d_raster_plan, (0.,500.,1.,1.,True,False)),
):
    call("extraction_error", method, *arguments)

print(json.dumps(records, ensure_ascii=True, allow_nan=False))
