"""Main bounds and both style transports must expose the P15/P16 policy."""
import copy
import json

import carbonplot_native as native
import numpy as np
import pytest

from test_transport import request, plain


@pytest.mark.parametrize('compact', [False, True])
def test_tight_snapshot_and_cached_style_errors(compact):
    payload = request(0, np.array([0., .4]), np.array([0., .4]))
    payload['config']['zero_origin'] = False
    layout = native.CarbonPlotLayout()
    prepare = layout.main_plot_render_snapshot if compact else layout.main_plot_snapshot
    snapshot = prepare(payload)
    assert snapshot['result']['main_scene']['tight_bounds'] is True
    assert snapshot['result']['main_scene']['bounds'] == [0., .4, 0., .4]
    config = copy.deepcopy(payload['config'])
    config['_carbon_axis_state'] = dict(y_padding=[0., 25.], limits={})
    styles = snapshot['result']['plot_edit']['series']
    updated = layout.main_plot_style(config, styles)
    assert updated['result']['main_scene']['bounds'] == [0., .4, 0., .5]
    config['_carbon_axis_state']['limits'] = dict(y=[-1e308, 1e308])
    with pytest.raises(ValueError, match='axis span exceeds the finite display range'):
        layout.main_plot_style(config, styles)
    with pytest.raises(ValueError, match='axis span exceeds the finite display range'):
        layout.main_plot_style_json(json.dumps(config), json.dumps(plain(styles)))


@pytest.mark.parametrize('compact', [False, True])
def test_initial_overflow_is_value_error(compact):
    payload = request(0, np.array([-1e308, 1e308]), np.array([0., .4]))
    payload['config']['zero_origin'] = False
    layout = native.CarbonPlotLayout()
    prepare = layout.main_plot_render_snapshot if compact else layout.main_plot_snapshot
    with pytest.raises(ValueError, match='axis span exceeds the finite display range'):
        prepare(payload)
