"""Scientific charts from arrays to PNG, SVG, PDF and interactive HTML.

    import carbonplot as cp

    fig = cp.Figure("Waves", x_label="Time (s)", y_label="U (V)")
    fig.line(t, u, name="measured").band(t, low, high)
    fig.save("waves.svg")

`Figure` has one method per chart type. The functions `plot`, `summary`,
`heatmap` and `contour` make a figure in one call.
"""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

import numpy as np

from . import _native
from ._figure import Figure, Page, _numbers, _pick, _respond, grid
from ._native import COLOR_RAMPS, THEMES, __version__

__all__ = [
    "COLOR_RAMPS",
    "THEMES",
    "Figure",
    "FitResult",
    "Page",
    "__version__",
    "bode",
    "contour",
    "fit",
    "grid",
    "heatmap",
    "joint",
    "plot",
    "summary",
]


def plot(
    x: Any,
    y: Any,
    *,
    kind: str = "line",
    name: str = "",
    color: str | None = None,
    line_width: float | None = None,
    x_err: Any = None,
    y_err: Any = None,
    **figure: Any,
) -> Figure:
    """A `line`, `scatter`, `line_markers`, `bar` or `scatter_fit` chart.

    `Figure.add` adds series. Other arguments go to `Figure`.
    """
    if kind not in ("line", "scatter", "line_markers", "bar", "scatter_fit"):
        raise ValueError(f"Unknown plot kind {kind!r}")
    own = Figure(**figure)
    own._repeat = {"kind": kind}
    return own.add(x, y, name=name, color=color, line_width=line_width, x_err=x_err, y_err=y_err)


def summary(groups: Mapping[str, Any], *, kind: str = "box", **figure: Any) -> Figure:
    """A `box`, `violin`, `histogram`, `mean` or `mean_sd` chart of named values."""
    if kind not in ("box", "violin", "histogram", "mean", "mean_sd"):
        raise ValueError(f"Unknown summary kind {kind!r}")
    own = Figure(**figure)
    if kind == "mean_sd":
        return own.mean(groups)
    if kind == "mean":
        return own.mean(groups, deviation=False)
    return getattr(own, kind)(groups)


def heatmap(
    z: Any,
    x: Any = None,
    y: Any = None,
    *,
    limits: Sequence[float] | None = None,
    colors: str | Sequence[str] | None = None,
    **figure: Any,
) -> Figure:
    """One colored cell per value. Rows of `z` follow Y."""
    return Figure(**figure).heatmap(z, x, y, limits=limits, colors=colors)


def contour(
    z: Any,
    x: Any = None,
    y: Any = None,
    *,
    levels: int | Any = 10,
    colors: str | Sequence[str] | None = None,
    **figure: Any,
) -> Figure:
    """Filled contours. `levels` is a number of bands or their edges."""
    return Figure(**figure).contour(z, x, y, levels=levels, colors=colors)


def bode(
    numerator: Sequence[float],
    denominator: Sequence[float],
    *,
    omega: Any = None,
    title: str = "",
    size: Sequence[int] = (900, 800),
    color: str | None = None,
    **figure: Any,
) -> Page:
    """Magnitude and phase of a transfer function.

    Both arguments are coefficients of s with the highest power first.
    """
    omega, re, im = _respond(numerator, denominator, omega)
    parts = []
    for kind, heading in (("bode_gain", title), ("bode_phase", "")):
        own = Figure(heading, x_scale="log", **figure)
        parts.append(own._put(kind, {"omega": omega, "re": re, "im": im}, {"color": color}))
    return grid(parts, columns=1, size=size)


def joint(
    x: Any,
    y: Any,
    *,
    kind: str = "scatter",
    bins: int = 30,
    data: Any = None,
    color: str | None = None,
    x_label: str = "",
    y_label: str = "",
    size: Sequence[int] = (800, 800),
    title: str = "",
    **figure: Any,
) -> Page:
    """Points of two variables with a histogram of each beside them.

    `kind` is `scatter`, `hexbin`, `density2d` or `histogram2d`.
    """
    if kind not in ("scatter", "hexbin", "density2d", "histogram2d"):
        raise ValueError(f"Unknown joint kind {kind!r}")
    x_label = x_label or (x if isinstance(x, str) else "")
    y_label = y_label or (y if isinstance(y, str) else "")
    x, y = (_numbers(_pick(v, data), n) for v, n in ((x, "x"), (y, "y")))
    if len(x) != len(y):
        raise ValueError("Expected equally sized columns")
    limits = []
    for values in (x, y):
        known = values[np.isfinite(values)]
        if not known.size:
            raise ValueError("Expected at least one finite value")
        room = (known.max() - known.min()) * 0.05 or 0.5
        limits.append((known.min() - room, known.max() + room))
    style = {"color": color} if color and kind == "scatter" else {}
    center = Figure(x_label=x_label, y_label=y_label, xlim=limits[0], ylim=limits[1], **figure)
    getattr(center, kind)(x, y, **style)
    shade = {"colors": [color]} if color else {}
    top = Figure(title, xlim=limits[0], **figure).histogram(x, bins=bins, **shade)
    side = Figure(ylim=limits[1], **figure).histogram(y, bins=bins, horizontal=True, **shade)
    return grid(
        [top, center, side],
        cells=[(0, 0), (0, 1), (1, 1)],
        widths=[3, 1],
        heights=[1, 3],
        size=size,
    )


@dataclass(frozen=True)
class FitResult:
    """Outcome of `fit`."""

    equation: str
    r2: float
    rmse: float
    params: dict[str, float]
    x: np.ndarray
    """Positions along the curve, with its values in `y`."""
    y: np.ndarray


def fit(x: Any, y: Any, model: str = "linear", *, unit: str = "K", log_x: bool = False, data: Any = None) -> FitResult:
    """Fit a curve. `Figure.fit` lists the models. Pairs with NaN are left out."""
    if unit not in ("K", "C"):
        raise ValueError(f"Expected the unit K or C, got {unit!r}")
    columns = [_numbers(_pick(v, data), n) for v, n in ((x, "x"), (y, "y"))]
    result = _native.fit(*columns, model, 273.15 if unit == "C" else 0.0, log_x)
    equation, r2, rmse, params, points = result
    curve = np.asarray(points, dtype=float).reshape(-1, 2)
    return FitResult(equation, r2, rmse, dict(params), curve[:, 0], curve[:, 1])
