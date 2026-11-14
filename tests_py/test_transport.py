# Port of D:/MySoftware/Datenburg/tests/test_carbon_plot_native_transport.py
# Source SHA-256: ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522
# Qt imports/tests omitted; PlotConfig replaced by explicit native config.
"""Ported lossless native transport expectations; Qt cases remain in Datenburg."""
import json
import math

import numpy as np
import pytest
from carbonplot_native import CarbonPlotLayout



def request(mode, x=None, y=None):
    x = np.array([0., .25, .5, .75, 1.]) if x is None else x
    y = np.array([1., 2., np.nan, -1., 4.]) if y is None else y
    entry = dict(id="source", name="Source", x=x, y=y, indices=[str(i) for i in range(len(x))],
                 style=dict(color="#2563EB", width=2, style=1,
                            marker=dict(shape="circle", count=3, size=7)))
    if mode == 7:
        entry.update(x_err=np.full(len(x), .1), y_err=np.full(len(x), .2))
    if mode == 12:
        entry["z"] = np.arange(len(x), dtype=float)
    return dict(config=dict(plot_type=mode, grid_visible=True, zero_origin=True, zero_origin_y=False), entries=[entry],
                axis_powers={"x": 0, "y": 0}, axis_limits={"x": None, "y": None},
                title="Exact Δ source", empty_message="Empty", language="en")


def plain(value):
    if isinstance(value, np.ndarray):
        return [float(v) if math.isfinite(v) else None for v in value]
    if isinstance(value, dict):
        return {k: plain(v) for k, v in value.items()}
    if isinstance(value, (tuple, list)):
        return [plain(v) for v in value]
    return value


def encoded(value):
    return json.dumps(value, sort_keys=True, ensure_ascii=True, allow_nan=False)


@pytest.mark.parametrize('mode', [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12])
def test_retained_legend_rename_preserves_geometry_and_survives_camera_refresh(mode):
    payload = request(mode)
    model = CarbonPlotLayout()
    before = model.main_plot_render_snapshot(payload)['result']
    after = model.main_plot_style(payload['config'], before['plot_edit']['series'], names=['Δ Stress'])['result']
    assert after['analysis']['series'][0]['name'] == 'Δ Stress'
    assert after['analysis']['series'][0]['points'] == before['analysis']['series'][0]['points']
    assert after['main_scene'] == before['main_scene']
    if mode in (4, 5, 9, 10):
        assert after['analysis']['x_categories'] == ['Δ Stress']
    with pytest.raises(ValueError, match='name count'):
        model.main_plot_style(payload['config'], before['plot_edit']['series'], names=[])
    again = model.main_plot_style(payload['config'], before['plot_edit']['series'])['result']
    assert again['analysis']['series'][0]['name'] == 'Δ Stress'
    if mode == 12:
        view = json.loads(model.main_plot_view_json('[-35, 15]'))['result']
        assert view['analysis']['series'][0]['name'] == 'Δ Stress'


def test_legend_rename_invalidates_screen_pixels_without_rebuilding_native_paths():
    model = CarbonPlotLayout()
    payload = request(0)
    before = model.main_plot_render_snapshot(payload)['result']
    state = json.dumps(dict(width=760, height=500, dpr=1, opaque=True))
    key = model.main_plot_screen_key(state)
    data_key = model.main_plot_screen_key(state, data_layer=True)
    model.main_plot_style(payload['config'], before['plot_edit']['series'], names=['Changed'])
    assert key != model.main_plot_screen_key(state)
    assert data_key == model.main_plot_screen_key(state, data_layer=True)
    relocated = json.dumps(dict(width=760, height=500, dpr=1, opaque=True,
                               _legend_placement={'horizontal_anchor': 'right'}, _legend_order=['source'],
                               _legend_size=[180., 90.]))
    assert data_key == model.main_plot_screen_key(relocated, data_layer=True)
    assert model.main_plot_screen_key(state) != model.main_plot_screen_key(relocated)
    preview = json.dumps(dict(width=760, height=500, dpr=1, opaque=True, _axis_title_preview={'x': [12., 22.]}))
    assert data_key == model.main_plot_screen_key(preview, data_layer=True)
    multiplier_preview = json.dumps(dict(width=760, height=500, dpr=1, opaque=True,
                                        _axis_multiplier_preview={'y': [20., 40.]}))
    assert data_key == model.main_plot_screen_key(multiplier_preview, data_layer=True)
    assert model.main_plot_screen_key(state) != model.main_plot_screen_key(multiplier_preview)
    legacy = CarbonPlotLayout()
    old = json.loads(legacy.main_plot_snapshot_json(json.dumps(plain(payload))))['result']
    updated = json.loads(legacy.main_plot_style_json(json.dumps(payload['config']),
                         json.dumps(old['plot_edit']['series']), names=['Legacy']))['result']
    assert updated['analysis']['series'][0]['name'] == 'Legacy'
    assert updated['main_scene'] == old['main_scene']


@pytest.mark.parametrize("mode", range(13))
def test_direct_snapshot_has_identical_values_and_scalar_types_to_json(mode):
    payload = request(mode)
    native = CarbonPlotLayout()
    result = native.main_plot_snapshot(payload)
    legacy = json.loads(CarbonPlotLayout().main_plot_snapshot_json(json.dumps(plain(payload))))
    assert encoded(result) == encoded(legacy)
    config = dict(payload["config"], grid_visible=True)
    styled = json.loads(native.main_plot_style_json(json.dumps(config), json.dumps(result["result"]["plot_edit"]["series"])))
    legacy_layout = CarbonPlotLayout()
    legacy_layout.main_plot_snapshot_json(json.dumps(plain(payload)))
    reference = json.loads(legacy_layout.main_plot_style_json(json.dumps(config), json.dumps(result["result"]["plot_edit"]["series"])))
    assert encoded(styled) == encoded(reference)


@pytest.mark.parametrize("x,y", [
    (np.array([-0., 1., 2.]), np.array([0., np.inf, -np.inf])),
    (np.arange(20., dtype=float)[::2], np.linspace(1e12, 1e12+1, 20)[::2]),
    (np.array([], dtype=float), np.array([], dtype=float)),
    (np.array([1.]), np.array([2.])),
])
def test_owned_arrays_keep_gaps_signed_zero_strides_and_source_identities(x, y):
    payload = request(0, x, y)
    expected = json.loads(CarbonPlotLayout().main_plot_snapshot_json(json.dumps(plain(payload))))
    observed = CarbonPlotLayout().main_plot_snapshot(payload)
    assert encoded(observed) == encoded(expected)
    x[:] = 33
    assert encoded(observed) == encoded(expected)


@pytest.mark.parametrize('mode', [0, 1, 2, 8])
def test_render_points_remain_complete_indexable_and_owned_across_snapshots(mode):
    payload = request(mode, np.arange(1000., dtype=float), np.arange(1000., dtype=float))
    layout = CarbonPlotLayout()
    result = layout.main_plot_render_snapshot(payload)['result']
    points = result['analysis']['series'][0]['points']
    assert len(points) == 1000
    assert points[-1]['source_index'] == 999
    assert [p['source_index'] for p in points[10:20:3]] == [10, 13, 16, 19]
    assert list(points)[0]['row_identity'] == '0'
    config = dict(payload['config'], grid_visible=True)
    styled = layout.main_plot_style(config, result['plot_edit']['series'])['result']
    assert styled['analysis']['series'][0]['points'][-1]['y'] == 999.
    layout.main_plot_render_snapshot(request(mode))
    payload['entries'][0]['y'][:] = 33
    assert points[-1]['y'] == 999.


@pytest.mark.parametrize('mode', [0, 1, 2, 8])
@pytest.mark.parametrize('count', [1, 3, 120])
def test_bulk_markers_keep_exact_full_resolution_selection_and_style_revision(mode, count):
    payload = request(mode, np.arange(50., dtype=float), np.linspace(-4., 5., 50))
    payload['entries'][0]['y'][12] = np.nan
    payload['entries'][0]['style']['marker']['count'] = count
    layout = CarbonPlotLayout()
    rendered = layout.main_plot_render_snapshot(payload)['result']
    reference = json.loads(CarbonPlotLayout().main_plot_snapshot_json(json.dumps(plain(payload))))['result']
    domain = [0., 50., -5., 6.]
    rect = [10., 20., 600., 400.]
    _, points = layout.main_plot_markers(0, domain, rect)
    expected = [[10.+((p['x']-domain[0])/(domain[1]-domain[0]))*600.,
                 420.-((p['y']-domain[2])/(domain[3]-domain[2]))*400.]
                for p in reference['main_scene']['markers']]
    np.testing.assert_array_equal(points, expected)
    revision = rendered['main_scene']['geometry_revision']
    styled = layout.main_plot_style(dict(payload['config'], grid_visible=True), rendered['plot_edit']['series'])['result']
    assert styled['main_scene']['geometry_revision'] == revision
    assert len(styled['analysis']['series'][0]['points']) == 49


def test_unaligned_strided_numpy_sources_copy_without_changing_values():
    values = np.ndarray((7,), dtype=np.float64, buffer=bytearray(57), offset=1)
    values[:] = [0., 1., 2., 3., 4., 5., 6.]
    assert not values.flags.aligned
    payload = request(0, values[::2], values[::-2])
    expected = json.loads(CarbonPlotLayout().main_plot_snapshot_json(json.dumps(plain(payload))))
    assert encoded(CarbonPlotLayout().main_plot_snapshot(payload)) == encoded(expected)
    rendered = CarbonPlotLayout().main_plot_render_snapshot(payload)['result']
    assert list(rendered['analysis']['series'][0]['points']) == expected['result']['analysis']['series'][0]['points']


def test_unchanged_render_reuses_geometry_and_mutated_source_invalidates_it():
    payload = request(0)
    native = CarbonPlotLayout()
    first = native.main_plot_render_snapshot(payload)['result']
    same = native.main_plot_render_snapshot(payload)['result']
    revision = first['main_scene']['geometry_revision']
    assert same['main_scene']['geometry_revision'] == revision
    assert list(same['analysis']['series'][0]['points']) == list(first['analysis']['series'][0]['points'])
    payload['entries'][0]['y'][0] = 123.
    changed = native.main_plot_render_snapshot(payload)['result']
    assert changed['main_scene']['geometry_revision'] != revision
    assert changed['analysis']['series'][0]['points'][0]['y'] == 123.
    assert first['analysis']['series'][0]['points'][0]['y'] == 1.


def test_screen_key_is_bounded_and_export_marker_api_stays_complete():
    native = CarbonPlotLayout()
    payload = request(1, np.arange(1000., dtype=float), np.ones(1000))
    native.main_plot_render_snapshot(payload)
    state = dict(width=960., height=600., dpr=1., opaque=True)
    key = native.main_plot_screen_key(json.dumps(state))
    assert key == native.main_plot_screen_key(json.dumps(state))
    assert native.main_plot_screen_key(json.dumps(dict(state, opaque=False))) is None
    assert native.main_plot_screen_key(json.dumps(dict(state, dpr=100.))) is None
    assert native.main_plot_screen_key(json.dumps(dict(state, width=0.))) is None
    assert native.main_plot_screen_key(json.dumps(dict(state, width=961.))) != key
    domain, rect = [300., 600., 0., 2.], [10., 10., 960., 600.]
    _, full = native.main_plot_markers(0, domain, rect)
    _, visible = native.main_plot_markers(0, domain, rect, 10.)
    assert len(full) == 1000 and 300 <= len(visible) < 330
    assert all(0. <= p[0] <= 980. for p in visible)
    # Screen culling changes neither the immutable source descriptor nor picking.
    assert native.main_plot_pick(domain, rect, full[450].tolist(), 1.)[1] == 450


def test_content_fingerprint_skips_transport_but_detects_mutation_and_style_replay():
    native = CarbonPlotLayout()
    payload = request(0, np.arange(50., dtype=float)[::2], np.linspace(0., 3., 50)[::2])
    first = native.main_plot_render_snapshot(payload)['result']
    assert native.main_transport_conversions == 1
    native.main_plot_render_snapshot(payload)
    assert native.main_transport_conversions == 1
    payload['entries'][0]['y'][10] = 99.
    changed = native.main_plot_render_snapshot(payload)['result']
    assert native.main_transport_conversions == 2
    assert changed['analysis']['series'][0]['points'][10]['y'] == 99.
    assert first['analysis']['series'][0]['points'][10]['y'] != 99.
    styles = [dict(changed['plot_edit']['series'][0], color='#DC2626')]
    native.main_plot_style(payload['config'], styles)
    restored = native.main_plot_render_snapshot(payload)['result']
    assert native.main_transport_conversions == 3
    assert restored['plot_edit']['series'][0]['color'] == '#2563EB'


def test_fingerprint_invalidates_after_full_json_snapshot():
    native=CarbonPlotLayout()
    payload=request(0)
    native.main_plot_render_snapshot(payload)
    alternate=plain(payload)
    alternate['entries'][0]['y'][0]=42.
    native.main_plot_snapshot_json(json.dumps(alternate))
    restored=native.main_plot_render_snapshot(payload)['result']
    assert restored['analysis']['series'][0]['points'][0]['y']==1.
    assert native.main_transport_conversions==2


@pytest.mark.parametrize('mode',range(13))
def test_content_cache_reuses_unchanged_input_for_every_main_chart(mode):
    native=CarbonPlotLayout()
    payload=request(mode)
    first=native.main_plot_render_snapshot(payload)['result']
    second=native.main_plot_render_snapshot(payload)['result']
    assert native.main_transport_conversions==1
    assert first['main_scene']['kind']==second['main_scene']['kind']
    assert first['analysis']['empty']==second['analysis']['empty']
