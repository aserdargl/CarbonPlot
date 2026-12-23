"""Scientific charts to PNG, SVG and PDF without a window."""

from collections.abc import Mapping, Sequence
from os import PathLike
from typing import Literal, TypeAlias

import numpy as np
from numpy.typing import NDArray

Column: TypeAlias = NDArray[np.floating] | NDArray[np.integer] | Sequence[float]
Matrix: TypeAlias = NDArray[np.floating] | NDArray[np.integer] | Sequence[Sequence[float]]
Scale: TypeAlias = Literal["linear", "log", "symlog"]
Limits: TypeAlias = tuple[float, float]
Colors: TypeAlias = Literal["blues", "viridis", "gray", "red_blue"] | Sequence[str]
Path: TypeAlias = str | PathLike[str]
Legend: TypeAlias = Literal[
    "auto", "top_right", "top_left", "bottom_right", "bottom_left", "outside_right", "hidden"
]

__version__: str

class Figure:
    def add(
        self,
        x: Column,
        y: Column,
        *,
        name: str = "",
        color: str | None = None,
        line_width: float | None = None,
        x_err: Column | None = None,
        y_err: Column | None = None,
    ) -> Figure:
        """Add a series to a figure made by `plot` and return the figure."""

    def save(self, path: Path, *, scale: float = 1.0) -> None:
        """Write .png, .svg or .pdf. `scale` multiplies PNG pixel density."""

    def to_svg(self) -> str: ...
    def to_pdf(self) -> bytes: ...
    def to_png(self, *, scale: float = 1.0) -> bytes: ...
    def _repr_svg_(self) -> str: ...

def plot(
    x: Column,
    y: Column,
    *,
    kind: Literal["line", "scatter", "line_markers", "bar", "scatter_fit"] = "line",
    name: str = "",
    color: str | None = None,
    line_width: float | None = None,
    x_err: Column | None = None,
    y_err: Column | None = None,
    title: str = "",
    x_label: str = "",
    y_label: str = "",
    x_scale: Scale = "linear",
    y_scale: Scale = "linear",
    xlim: Limits | None = None,
    ylim: Limits | None = None,
    legend: Legend = "auto",
    size: tuple[int, int] = (960, 600),
    font: Path | None = None,
) -> Figure: ...

def summary(
    groups: Mapping[str, Column],
    *,
    kind: Literal["box", "violin", "histogram", "mean", "mean_sd"] = "box",
    title: str = "",
    x_label: str = "",
    y_label: str = "",
    x_scale: Scale = "linear",
    y_scale: Scale = "linear",
    xlim: Limits | None = None,
    ylim: Limits | None = None,
    legend: Legend = "auto",
    size: tuple[int, int] = (960, 600),
    font: Path | None = None,
) -> Figure: ...

def heatmap(
    z: Matrix,
    x: Column | None = None,
    y: Column | None = None,
    *,
    limits: Limits | None = None,
    colors: Colors | None = None,
    title: str = "",
    x_label: str = "",
    y_label: str = "",
    xlim: Limits | None = None,
    ylim: Limits | None = None,
    size: tuple[int, int] = (960, 600),
    font: Path | None = None,
) -> Figure:
    """Row `i` of `z` lies at `y[i]`, increasing upward."""

def contour(
    z: Matrix,
    x: Column | None = None,
    y: Column | None = None,
    *,
    levels: int | Column | None = None,
    colors: Colors | None = None,
    title: str = "",
    x_label: str = "",
    y_label: str = "",
    xlim: Limits | None = None,
    ylim: Limits | None = None,
    size: tuple[int, int] = (960, 600),
    font: Path | None = None,
) -> Figure:
    """`levels` is a number of equal bands (10 by default) or the band edges themselves.

    Figures with the same edges share one color scale."""

def grid(
    figures: Sequence[Figure], *, columns: int = 2, size: tuple[int, int] = (1200, 800)
) -> Figure: ...
