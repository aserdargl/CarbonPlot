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
