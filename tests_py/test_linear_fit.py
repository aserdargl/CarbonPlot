import numpy as np
import pytest
from carbonplot_native import CarbonPlotLayout


def test_numpy_fit():
    layout = CarbonPlotLayout()
    x = np.arange(10000, dtype=np.float64)
    x.flags.writeable = False
    assert layout.linear_fit(x, 2*x+1) == pytest.approx((2, 1, 1, 0))
    with pytest.raises(ValueError, match="LengthMismatch"):
        layout.linear_fit(x, x[:-1])
    with pytest.raises(ValueError):
        layout.linear_fit(x[::2], x[::2])


@pytest.mark.parametrize("offset,step", [(1e12, 1.), (0., 1e-12), (0., 1e-18), (1e15, .125)])
def test_translated_and_small_spans(offset, step):
    t = np.arange(6, dtype=np.float64)
    fit = CarbonPlotLayout().linear_fit(offset + t*step, 3*t + 2)
    assert fit == pytest.approx((3/step, 2 - 3*offset/step, 1, 0), abs=1e-12)


def test_constant_columns():
    x = np.arange(6, dtype=np.float64)
    assert CarbonPlotLayout().linear_fit(x, x*0+4) == (0, 4, 1, 0)
    with pytest.raises(ValueError, match="Singular"):
        CarbonPlotLayout().linear_fit(x*0, x)
