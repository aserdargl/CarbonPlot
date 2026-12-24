"""Figures, their layers and pages of figures."""

from __future__ import annotations

import copy
import json
import os
import tempfile
from collections.abc import Iterable, Mapping, Sequence
from pathlib import Path
from typing import Any

import numpy as np

from . import _native

Table = Any
"""Anything with columns by name: a dict, or a pandas or Polars data frame."""


def _plain(value: Any) -> Any:
    """JSON form of NumPy values."""
    if isinstance(value, np.generic):
        return value.item()
    if isinstance(value, np.ndarray):
        return value.tolist()
    if isinstance(value, os.PathLike):
        return os.fspath(value)
    raise TypeError(f"Unexpected setting of type {type(value).__name__}")


def _dump(value: Any) -> str:
    return json.dumps(value, default=_plain, allow_nan=False)


def _set(**options: Any) -> dict[str, Any]:
    """Options without the ones that were not given."""
    return {name: value for name, value in options.items() if value is not None}


def _pick(value: Any, data: Table | None) -> Any:
    """A column of `data` by name, or the value itself."""
    if isinstance(value, str):
        if data is None:
            raise ValueError(f"Column {value!r} needs data=")
        try:
            return data[value]
        except Exception as error:
            raise ValueError(f"The data has no column {value!r}") from error
    return value


def _array(value: Any, name: str, dimensions: int = 1) -> np.ndarray:
    array = np.asarray(value)
    if array.ndim != dimensions:
        words = {1: "one", 2: "two", 3: "three"}
        raise ValueError(f"{name} must be {words[dimensions]}-dimensional")
    if array.dtype.kind == "c":
        raise ValueError(f"{name} must be real")
    return array


def _numbers(value: Any, name: str, dimensions: int = 1) -> np.ndarray:
    """A flat copy as float64, so later changes to the input do not matter."""
    array = _array(value, name, dimensions)
    try:
        return np.array(array, dtype=np.float64, order="C").ravel()
    except (TypeError, ValueError) as error:
        raise ValueError(f"{name} must hold numbers") from error


def _is_time(array: np.ndarray) -> bool:
    if array.dtype.kind == "M":
        return True
    first = next((v for v in array if v is not None), None) if array.dtype == object else None
    return hasattr(first, "isoformat")


def _seconds(array: np.ndarray) -> np.ndarray:
    """Seconds since 1970-01-01 UTC. Missing times become NaN."""
    if array.dtype == object:
        # Aware times are converted to UTC, naive ones are taken as they are.
        def naive(v: Any) -> Any:
            offset = getattr(v, "utcoffset", lambda: None)()
            return v.replace(tzinfo=None) - offset if offset is not None else v

        array = np.array([None if v is None else naive(v) for v in array], dtype="datetime64[us]")
    seconds = array.astype("datetime64[ns]").astype(np.int64) / 1e9
    seconds[np.isnat(array)] = np.nan
    return seconds


def _groups(groups: Any, by: Any, data: Table | None) -> dict[str, np.ndarray]:
    """Named columns from a mapping, a data frame, or values split by a key."""
    if by is not None:
        values = np.asarray(_pick(groups, data))
        keys = np.asarray(_pick(by, data))
        if values.shape != keys.shape:
            raise ValueError("Expected one group per value")
        order = list(dict.fromkeys(keys.tolist()))
        groups = {str(key): values[keys == key] for key in order}
    elif isinstance(groups, str):
        groups = {groups: _pick(groups, data)}
    elif hasattr(groups, "get_columns"):
        groups = {column.name: column for column in groups.get_columns()}
    elif not hasattr(groups, "items"):
        raise ValueError("Expected a mapping of names to values")
    return {str(name): _numbers(values, str(name)) for name, values in groups.items()}


class Output:
    """Something that can be saved and shown."""

    _font: bytes | None

    def _page(self) -> tuple[dict[str, Any], list[np.ndarray]]:
        raise NotImplementedError

    def _render(self, format: str, scale: float = 1.0) -> bytes:
        page, columns = self._page()
        return _native.render(_dump(page), columns, format, scale, self._font)

    def save(self, path: str | os.PathLike[str], *, scale: float = 1.0) -> None:
        """Write a .png, .svg, .pdf or .html file. `scale` multiplies the pixels of a PNG."""
        path = Path(path)
        kind = path.suffix.lower()
        if kind == ".html":
            data = self.to_html().encode()
        elif kind in (".png", ".svg", ".pdf"):
            data = self._render(kind[1:], scale)
        else:
            raise ValueError("Expected a .png, .svg, .pdf or .html path")
        # A failed write leaves an existing file as it was.
        handle, part = tempfile.mkstemp(dir=path.parent, prefix=f".{path.name}.")
        try:
            with os.fdopen(handle, "wb") as file:
                file.write(data)
            if os.name != "nt":
                # mkstemp makes private files.
                mask = os.umask(0)
                os.umask(mask)
                os.chmod(part, 0o666 & ~mask)
            os.replace(part, path)
        except BaseException:
            os.unlink(part)
            raise

    def to_png(self, *, scale: float = 1.0) -> bytes:
        return self._render("png", scale)

    def to_svg(self) -> str:
        return self._render("svg").decode()

    def to_pdf(self) -> bytes:
        return self._render("pdf")

    def to_html(self, *, link: str | None = None, responsive: bool = False) -> str:
        """A web page with the interactive chart that works without a network.

        `responsive` follows the width of the window. Charts of one page with
        the same `link` share their X range.
        """
        from ._web import document

        page, columns = self._page()
        return document(_dump(page), columns, self._title(), link, responsive)

    def show(self) -> None:
        """Open the interactive chart in the web browser."""
        import webbrowser

        handle, path = tempfile.mkstemp(prefix="carbonplot-", suffix=".html")
        with os.fdopen(handle, "w", encoding="utf-8") as file:
            file.write(self.to_html())
        webbrowser.open(Path(path).as_uri())

    def interactive(self) -> Any:
        """The interactive chart as the result of a Jupyter cell."""
        import html

        from IPython.display import HTML

        width, height = self._size()
        page = html.escape(self.to_html(), quote=True)
        return HTML(
            f'<iframe srcdoc="{page}" width="{width + 24}" height="{height + 24}" '
            'style="border:0" title="Interactive chart"></iframe>'
        )

    def _repr_svg_(self) -> str:
        return self.to_svg()

    def _title(self) -> str:
        raise NotImplementedError

    def _size(self) -> tuple[int, int]:
        raise NotImplementedError


class Figure(Output):
    """One chart. Every method that adds something returns the figure.

    Columns can be arrays, lists, or names of columns in `data`. NaN marks
    missing values. Dates and names work as X values.

    Layers share these settings: `name` for the legend, `color` as `#rrggbb`,
    `width`, `dash` (`dashed`, `dotted`, `dashdot`, `longdash` or lengths),
    `alpha`, `fill_alpha`, `marker` (`circle`, `square`, `diamond`, `triangle`,
    `triangle_down`, `pentagon`, `hexagon`, `star`, `plus` or `cross`),
    `marker_size`, `marker_outline`, `axis="right"` and `order`, where larger
    numbers are in front.
    """

    def __init__(
        self,
        title: str = "",
        *,
        x_label: str = "",
        y_label: str = "",
        y2_label: str = "",
        z_label: str = "",
        colorbar_label: str = "",
        x_scale: str = "linear",
        y_scale: str = "linear",
        y2_scale: str = "linear",
        xlim: Sequence[float] | None = None,
        ylim: Sequence[float] | None = None,
        y2lim: Sequence[float] | None = None,
        theme: str | Mapping[str, Any] = "default",
        legend: str = "auto",
        grid: bool = True,
        minor_grid: bool = False,
        zero_line: bool | None = None,
        axes: bool = True,
        equal: bool = False,
        camera: Sequence[float] | None = None,
        size: Sequence[int] = (960, 600),
        font: str | os.PathLike[str] | None = None,
    ) -> None:
        self._font = _load_font(font)
        self._layers: list[dict[str, Any]] = []
        self._insets: list[tuple[list[float], Figure]] = []
        # Kind that `add` repeats.
        self._repeat: dict[str, Any] | None = None
        self._chart = _set(
            title=title,
            x_label=x_label,
            y_label=y_label,
            y2_label=y2_label,
            z_label=z_label,
            colorbar_label=colorbar_label,
            theme=theme if isinstance(theme, str) else dict(theme),
            grid=grid,
            minor_grid=minor_grid,
            zero_line=zero_line,
            axes=axes,
            equal=equal,
            camera=None if camera is None else list(camera),
            size=list(size),
        )
        if legend not in _LEGENDS:
            raise ValueError(f"Unknown legend position {legend!r}. Use one of: {', '.join(_LEGENDS)}")
        self._chart["legend"] = legend
        self._chart |= {"x": {}, "y": {}, "y2": {}}
        self.axis("x", scale=x_scale, limits=xlim)
        self.axis("y", scale=y_scale, limits=ylim)
        self.axis("y2", scale=y2_scale, limits=y2lim)

    def axis(
        self,
        which: str,
        *,
        scale: str | None = None,
        limits: Sequence[float] | None = None,
        invert: bool | None = None,
        ticks: Any = None,
        labels: Sequence[str] | None = None,
        format: str | Mapping[str, int] | None = None,
        prefix: str | None = None,
        suffix: str | None = None,
        rotation: float | None = None,
        time: bool | None = None,
    ) -> Figure:
        """Change the `x`, `y` or right `y2` axis.

        `scale` is `linear`, `log` or `symlog`. `format` is `auto`, `si`, or a
        number of digits in `{"fixed": 2}`, `{"percent": 0}` or
        `{"scientific": 1}`. Dates work as limits and ticks.
        """
        if which not in ("x", "y", "y2"):
            raise ValueError(f"Expected the axis x, y or y2, got {which!r}")
        own = dict(self._chart[which])

        def places(value: Any, name: str) -> list[float]:
            array = _array(value, name)
            if _is_time(array):
                own["time"] = True
                return _seconds(array).tolist()
            return _numbers(array, name).tolist()

        if limits is not None:
            low, high = places(limits, f"{which}lim")
            if not low < high:
                raise ValueError(
                    f"{which}lim must be increasing and lie on the axis scale, got ({low}, {high}). "
                    "Use axis(..., invert=True) to turn an axis around"
                )
            own["limits"] = [low, high]
        if ticks is not None:
            own["ticks"] = places(ticks, "ticks")
        own |= _set(
            scale=scale,
            invert=invert,
            tick_labels=None if labels is None else [str(v) for v in labels],
            format=dict(format) if isinstance(format, Mapping) else format,
            prefix=prefix,
            suffix=suffix,
            rotation=rotation,
            time=time,
        )
        chart = {**self._chart, which: own}
        try:
            _native.check(_dump(chart), [])
        except ValueError as error:
            if limits is not None and "limits" in str(error):
                raise ValueError(f"{which}lim must be increasing and lie on the axis scale") from None
            raise
        self._chart = chart
        return self

    def _put(
        self,
        kind: str,
        columns: Mapping[str, Any],
        options: Mapping[str, Any],
        *,
        data: Table | None = None,
        names: Mapping[str, Any] | None = None,
        axes: Mapping[str, str] | None = None,
    ) -> Figure:
        """Check a layer and add it. `axes` tells which columns lie on X or Y,
        where dates and names have a meaning."""
        chart = copy.deepcopy(self._chart)
        layer: dict[str, Any] = {"kind": kind, **_set(**options)}
        for key, value in columns.items():
            if value is None:
                continue
            label = value if isinstance(value, str) else None
            value = _pick(value, data)
            axis = (axes or {}).get(key)
            if axis is None:
                layer[key] = _numbers(value, key)
                continue
            array = _array(value, key)
            own = chart[axis]
            if _is_time(array):
                own["time"] = True
                layer[key] = _seconds(array)
            elif array.dtype.kind in "UO" and array.size and all(isinstance(v, str) for v in array.tolist()):
                known = own.setdefault("categories", [])
                known += [v for v in dict.fromkeys(array.tolist()) if v not in known]
                places = {name: float(i) for i, name in enumerate(known)}
                layer[key] = np.array([places[v] for v in array.tolist()])
            else:
                layer[key] = _numbers(array, key)
            title = f"{axis}_label"
            if label and not chart.get(title):
                chart[title] = label
        for i, (name, values) in enumerate((names or {}).items()):
            layer.setdefault("names", []).append(name)
            layer[f"values.{i}"] = values
        single = {**chart, "layers": [layer]}
        _native.check(*_split(single))
        self._chart = chart
        self._layers.append(layer)
        return self

    def _series(
        self, kind: str, x: Any, y: Any, data: Table | None, options: Mapping[str, Any], **more: Any
    ) -> Figure:
        options = dict(options)
        if isinstance(y, str):
            options.setdefault("name", y)
        columns = {"x": x, "y": y, **more}
        return self._put(kind, columns, options, data=data, axes={"x": "x", "y": "y"})

    # Lines, areas and bars

    def line(
        self,
        x: Any,
        y: Any,
        *,
        name: str | None = None,
        color: str | None = None,
        width: float | None = None,
        dash: str | Sequence[float] | None = None,
        alpha: float | None = None,
        markers: bool = False,
        marker: str | None = None,
        marker_size: float | None = None,
        x_err: Any = None,
        y_err: Any = None,
        axis: str | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """A line. NaN breaks it."""
        options = _set(
            name=name,
            color=color,
            width=width,
            dash=dash,
            alpha=alpha,
            markers=markers or marker is not None,
            marker=marker,
            marker_size=marker_size,
            axis=axis,
        )
        return self._series("line", x, y, data, options | style, x_err=x_err, y_err=y_err)

    def scatter(
        self,
        x: Any,
        y: Any,
        *,
        name: str | None = None,
        color: str | None = None,
        sizes: Any = None,
        values: Any = None,
        colors: str | Sequence[str] | None = None,
        limits: Sequence[float] | None = None,
        alpha: float | None = None,
        marker: str | None = None,
        marker_size: float | None = None,
        x_err: Any = None,
        y_err: Any = None,
        axis: str | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """Points. `sizes` sets their diameters, and `values` with the ramp
        `colors` their colors."""
        options = _set(
            name=name,
            color=color,
            colors=colors,
            limits=limits,
            alpha=alpha,
            marker=marker,
            marker_size=marker_size,
            axis=axis,
        )
        more = {"sizes": sizes, "values": values, "x_err": x_err, "y_err": y_err}
        return self._series("scatter", x, y, data, options | style, **more)

    def errorbar(
        self, x: Any, y: Any, *, x_err: Any = None, y_err: Any = None, data: Table | None = None, **style: Any
    ) -> Figure:
        """Error bars without points."""
        return self._series("errorbar", x, y, data, style, x_err=x_err, y_err=y_err)

    def area(self, x: Any, y: Any, *, base: float = 0.0, data: Table | None = None, **style: Any) -> Figure:
        """A line and the filled area down to `base`."""
        return self._series("area", x, y, data, {"base": base, **style})

    def band(
        self, x: Any, low: Any, high: Any, *, edges: bool = False, data: Table | None = None, **style: Any
    ) -> Figure:
        """The area between two curves, such as a confidence band."""
        columns = {"x": x, "low": low, "high": high}
        axes = {"x": "x", "low": "y", "high": "y"}
        return self._put("band", columns, {"edges": edges, **style}, data=data, axes=axes)

    def step(self, x: Any, y: Any, *, where: str = "after", data: Table | None = None, **style: Any) -> Figure:
        """A staircase that changes `after`, `before` or in the `middle` of samples."""
        return self._series("step", x, y, data, {"where": where, **style})

    def stem(self, x: Any, y: Any, *, base: float = 0.0, data: Table | None = None, **style: Any) -> Figure:
        """A point on a thin line from `base` for every sample."""
        return self._series("stem", x, y, data, {"base": base, **style})

    def stacked_area(
        self,
        x: Any,
        groups: Any,
        *,
        mode: str = "stack",
        colors: Sequence[str] | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """Areas on top of each other. `mode` is `stack`, `percent` or `stream`."""
        options = {"mode": mode, "colors": colors, **style}
        names = _groups(groups, None, data)
        return self._put("stacked_area", {"x": x}, options, data=data, names=names, axes={"x": "x"})

    def bar(
        self,
        x: Any,
        y: Any,
        *,
        mode: str = "group",
        horizontal: bool = False,
        labels: bool = False,
        bar_width: float | None = None,
        colors: Sequence[str] | None = None,
        y_err: Any = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """Bars at `x`, which can hold names.

        `y` is one column or a mapping of names to columns. `mode` places them
        side by side (`group`), on top of each other (`stack`) or as shares
        (`percent`). `labels` writes the values.
        """
        options = {
            "mode": mode,
            "horizontal": horizontal or None,
            "labels": labels or None,
            "bar_width": bar_width,
            "colors": colors,
            **style,
        }
        axes = {"x": "y" if horizontal else "x"}
        columns = {"x": x, "y_err": y_err}
        if hasattr(y, "items") and not hasattr(y, "dtype") or hasattr(y, "get_columns"):
            return self._put("bar", columns, options, data=data, names=_groups(y, None, data), axes=axes)
        if isinstance(y, str):
            options.setdefault("name", y)
        return self._put("bar", {**columns, "y": y}, options, data=data, axes=axes)

    def waterfall(
        self, names: Sequence[str], changes: Any, *, total: str = "Total", colors: Sequence[str] | None = None
    ) -> Figure:
        """A running total. `colors` are for gains, losses and the total."""
        options = {"names": [str(n) for n in names], "total": total, "colors": colors}
        return self._put("waterfall", {"values": changes}, options)

    def fit(
        self,
        x: Any,
        y: Any,
        model: str = "linear",
        *,
        interval: bool = False,
        equation: bool = False,
        unit: str | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """The fitted curve without the points.

        `model` is `linear`, `quadratic`, `cubic`, `exponential`, `power`,
        `boltzmann` or `arrhenius` with temperatures in the `unit` K or C.
        `interval` shades the 95% confidence band of a straight line and
        `equation` writes the result into the legend. `color="previous"` takes
        the color of the layer before. See also `carbonplot.fit`.
        """
        options = {"model": model, "interval": interval, "equation": equation, "unit": unit, **style}
        columns = {"x": x, "y": y}
        return self._put("fit", columns, options, data=data, axes={"x": "x", "y": "y"})

    # Statistics

    def _values(self, kind: str, values: Any, data: Table | None, options: dict[str, Any]) -> Figure:
        if isinstance(values, str):
            options.setdefault("name", values)
        return self._put(kind, {"values": values}, options, data=data)

    def _samples(
        self, kind: str, groups: Any, by: Any, data: Table | None, options: Mapping[str, Any]
    ) -> Figure:
        return self._put(kind, {}, options, names=_groups(groups, by, data))

    def kde(
        self,
        values: Any,
        *,
        bandwidth: float | None = None,
        filled: bool = True,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """A smooth density curve."""
        return self._values("kde", values, data, {"bandwidth": bandwidth, "filled": filled, **style})

    def ecdf(self, values: Any, *, data: Table | None = None, **style: Any) -> Figure:
        """The share of values at or below each value."""
        return self._values("ecdf", values, data, style)

    def qq(self, values: Any, *, data: Table | None = None, **style: Any) -> Figure:
        """Values against normal quantiles."""
        return self._values("qq", values, data, style)

    def histogram(
        self,
        groups: Any,
        *,
        bins: int | None = None,
        range: Sequence[float] | None = None,
        density: bool = False,
        cumulative: bool = False,
        outline: bool = False,
        by: Any = None,
        data: Table | None = None,
        **options: Any,
    ) -> Figure:
        """Histograms on shared bins from one column or a mapping of names to columns."""
        if not (isinstance(groups, str) or hasattr(groups, "get_columns")) and (
            hasattr(groups, "dtype") or not hasattr(groups, "items")
        ):
            groups = groups if by is not None else {options.pop("name", ""): groups}
        options |= {
            "bins": bins,
            "range": range,
            "density": density,
            "cumulative": cumulative,
            "outline": outline,
        }
        return self._samples("histogram", groups, by, data, options)

    def box(self, groups: Any, *, by: Any = None, data: Table | None = None, **options: Any) -> Figure:
        """Box plots with outliers beyond 1.5 times the quartile range.

        `groups` maps names to values. With `by`, it is one column that is
        split by the values of another. This holds for `violin`, `mean`,
        `strip`, `swarm` and `ridgeline` as well.
        """
        return self._samples("box", groups, by, data, options)

    def violin(self, groups: Any, *, by: Any = None, data: Table | None = None, **options: Any) -> Figure:
        """Densities with the mean, median and range."""
        return self._samples("violin", groups, by, data, options)

    def mean(
        self, groups: Any, *, deviation: bool = True, by: Any = None, data: Table | None = None, **options: Any
    ) -> Figure:
        """Bars for the means with the standard deviation."""
        return self._samples("mean_sd" if deviation else "mean", groups, by, data, options)

    def strip(
        self, groups: Any, *, jitter: float = 0.35, by: Any = None, data: Table | None = None, **options: Any
    ) -> Figure:
        """Every value as a point, spread sideways at random."""
        return self._samples("strip", groups, by, data, {"jitter": jitter, **options})

    def swarm(self, groups: Any, *, by: Any = None, data: Table | None = None, **options: Any) -> Figure:
        """Every value as a point with near values side by side."""
        return self._samples("swarm", groups, by, data, options)

    def ridgeline(
        self, groups: Any, *, overlap: float = 1.6, by: Any = None, data: Table | None = None, **options: Any
    ) -> Figure:
        """One density curve per row."""
        return self._samples("ridgeline", groups, by, data, {"overlap": overlap, **options})

    def _pairs(self, kind: str, x: Any, y: Any, data: Table | None, options: Mapping[str, Any]) -> Figure:
        return self._put(kind, {"x": x, "y": y}, options, data=data, axes={"x": "x", "y": "y"})

    def histogram2d(
        self,
        x: Any,
        y: Any,
        *,
        bins: Sequence[int] = (60, 40),
        colors: str | Sequence[str] | None = None,
        limits: Sequence[float] | None = None,
        data: Table | None = None,
    ) -> Figure:
        """Colored counts per cell. Suits millions of points."""
        options = {"bins": list(bins), "colors": colors, "limits": limits}
        return self._pairs("hist2d", x, y, data, options)

    def hexbin(
        self,
        x: Any,
        y: Any,
        *,
        bins: int = 30,
        colors: str | Sequence[str] | None = None,
        data: Table | None = None,
    ) -> Figure:
        """Colored counts per hexagon."""
        return self._pairs("hexbin", x, y, data, {"bins": bins, "colors": colors})

    def density2d(
        self,
        x: Any,
        y: Any,
        *,
        levels: int = 8,
        colors: str | Sequence[str] | None = None,
        data: Table | None = None,
    ) -> Figure:
        """A smooth density of points as filled contours."""
        return self._pairs("density2d", x, y, data, {"levels": levels, "colors": colors})

    def correlation(
        self,
        groups: Any,
        *,
        digits: int | None = 2,
        colors: str | Sequence[str] | None = None,
    ) -> Figure:
        """Pearson correlations between columns."""
        options = {"colors": colors, "digits": digits}
        return self._put("correlation", {}, options, names=_groups(groups, None, None))

    def matrix(
        self,
        z: Any,
        rows: Sequence[Any],
        columns: Sequence[Any],
        *,
        digits: int | None = 2,
        colors: str | Sequence[str] | None = None,
        limits: Sequence[float] | None = None,
    ) -> Figure:
        """A heatmap with names and the values in the cells."""
        z = _array(z, "z", 2)
        if z.shape != (len(rows), len(columns)):
            raise ValueError(f"z has the shape {z.shape} but there are {len(rows)} rows and {len(columns)} columns")
        options = {
            "rows": [str(v) for v in rows],
            "columns": [str(v) for v in columns],
            "digits": digits,
            "colors": colors,
            "limits": limits,
        }
        return self._put("matrix", {"z": z.ravel()}, options)

    # Fields

    def _grid(self, kind: str, z: Any, x: Any, y: Any, options: Mapping[str, Any], **more: Any) -> Figure:
        z = _array(z, "z", 2)
        rows, columns = z.shape
        for name, axis, count, side in (("x", x, columns, "columns"), ("y", y, rows, "rows")):
            if axis is not None and len(axis) != count:
                raise ValueError(f"{name} has {len(axis)} values but z has {count} {side}")
        flat = {"z": _numbers(z, "z", 2), "x": x, "y": y, **more}
        axes = {"x": "x", "y": "y"} if kind in ("heatmap", "contour") else {}
        return self._put(kind, flat, {"shape": [rows, columns], **options}, axes=axes)

    def heatmap(
        self,
        z: Any,
        x: Any = None,
        y: Any = None,
        *,
        limits: Sequence[float] | None = None,
        colors: str | Sequence[str] | None = None,
    ) -> Figure:
        """One colored cell per value. Rows of `z` follow Y."""
        return self._grid("heatmap", z, x, y, {"limits": limits, "colors": colors})

    def contour(
        self,
        z: Any,
        x: Any = None,
        y: Any = None,
        *,
        levels: int | Any = 10,
        colors: str | Sequence[str] | None = None,
    ) -> Figure:
        """Filled contours. `levels` is a number of bands or their edges."""
        options: dict[str, Any] = {"colors": colors}
        if isinstance(levels, (int, np.integer)):
            return self._grid("contour", z, x, y, {**options, "levels": int(levels)})
        return self._grid("contour", z, x, y, options, levels=levels)

    def tricontour(
        self,
        x: Any,
        y: Any,
        z: Any,
        *,
        triangles: Any = None,
        levels: int = 10,
        colors: str | Sequence[str] | None = None,
        mesh: bool = False,
        data: Table | None = None,
    ) -> Figure:
        """Filled contours of scattered points or of a triangle mesh."""
        columns = {"x": x, "y": y, "z": z, "triangles": _faces(triangles)}
        options = {"levels": levels, "colors": colors, "mesh": mesh}
        return self._put("tricontour", columns, options, data=data)

    def trimesh(self, x: Any, y: Any, *, triangles: Any = None, data: Table | None = None, **style: Any) -> Figure:
        """The edges of a triangle mesh."""
        return self._put("trimesh", {"x": x, "y": y, "triangles": _faces(triangles)}, style, data=data)

    def quiver(
        self,
        x: Any,
        y: Any,
        u: Any,
        v: Any,
        *,
        length: float = 0.07,
        colors: str | Sequence[str] | None = None,
        **style: Any,
    ) -> Figure:
        """Arrows. The longest one spans `length` of the X range."""
        flat = {k: np.ravel(value) for k, value in {"x": x, "y": y, "u": u, "v": v}.items()}
        return self._put("quiver", flat, {"length": length, "colors": colors, **style})

    def streamlines(
        self,
        x: Any,
        y: Any,
        u: Any,
        v: Any,
        *,
        density: float = 1.0,
        colors: str | Sequence[str] | None = None,
        **style: Any,
    ) -> Figure:
        """Lines along a vector field on a grid. Rows of `u` and `v` follow Y."""
        flat = {"x": x, "y": y, "u": _numbers(u, "u", 2), "v": _numbers(v, "v", 2)}
        return self._put("streamlines", flat, {"density": density, "colors": colors, **style})

    def spectrogram(
        self,
        signal: Any,
        rate: float = 1.0,
        *,
        window: int = 256,
        colors: str | Sequence[str] | None = None,
        limits: Sequence[float] | None = None,
    ) -> Figure:
        """Power in dB over time and frequency. `window` is a power of two."""
        options = {"rate": rate, "window": window, "colors": colors, "limits": limits}
        return self._put("spectrogram", {"values": signal}, options)

    def cascade(
        self,
        x: Any,
        curves: Any,
        *,
        shift: Sequence[float] = (0.0, 1.0),
        colors: Sequence[str] | None = None,
        width: float | None = None,
        data: Table | None = None,
    ) -> Figure:
        """Curves shifted against each other, such as spectra of a series."""
        options = {"shift": list(shift), "colors": colors, "width": width}
        names = _groups(curves, None, data)
        return self._put("cascade", {"x": x}, options, data=data, names=names, axes={"x": "x"})

    # Special axes

    def polar(
        self,
        theta: Any,
        r: Any,
        *,
        shape: str = "line",
        limit: float | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """Radii over angles in radians. `shape` is `line`, `points` or `area`."""
        options = {"shape": shape, "limit": limit, **style}
        return self._put("polar", {"theta": theta, "r": r}, options, data=data)

    def ternary(
        self,
        a: Any,
        b: Any,
        c: Any,
        *,
        names: Sequence[str] = ("A", "B", "C"),
        shape: str = "points",
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        """Shares of three parts. They do not need to add up to one."""
        options = {"names": list(names), "shape": shape, **style}
        return self._put("ternary", {"a": a, "b": b, "c": c}, options, data=data)

    def radar(
        self, axes: Sequence[str], values: Any, *, limit: float | None = None, **style: Any
    ) -> Figure:
        """Values of zero or more on spokes."""
        options = {"axes": [str(a) for a in axes], "limit": limit, **style}
        return self._put("radar", {"values": values}, options)

    def smith(self, impedance: Any, *, reference: float = 50.0, shape: str = "line", **style: Any) -> Figure:
        """Complex impedances on a Smith chart."""
        z = np.ravel(np.asarray(impedance, dtype=complex))
        return self._put("smith", {"re": z.real, "im": z.imag}, {"reference": reference, "shape": shape, **style})

    def wind_rose(
        self,
        direction: Any,
        speed: Any,
        *,
        sectors: int = 16,
        limits: Sequence[float] | None = None,
        colors: str | Sequence[str] | None = None,
        data: Table | None = None,
    ) -> Figure:
        """Shares by direction in degrees from north, stacked by speed."""
        columns = {"direction": direction, "speed": speed, "limits": limits}
        return self._put("windrose", columns, {"sectors": sectors, "colors": colors}, data=data)

    def nyquist(
        self, numerator: Sequence[float], denominator: Sequence[float], *, omega: Any = None, **style: Any
    ) -> Figure:
        """The response of a transfer function in the complex plane.

        Both arguments are coefficients of s with the highest power first.
        """
        _, re, im = _respond(numerator, denominator, omega)
        return self._put("nyquist", {"re": re, "im": im}, style)

    # Shares, flows, schedules and hierarchies

    def pie(
        self,
        names: Sequence[str],
        values: Any,
        *,
        hole: float = 0.0,
        legend: bool = False,
        colors: Sequence[str] | None = None,
    ) -> Figure:
        """Shares of a whole. A `hole` such as 0.5 makes a donut."""
        options = {"names": [str(n) for n in names], "hole": hole, "legend": legend, "colors": colors}
        return self._put("pie", {"values": values}, options)

    def treemap(self, names: Sequence[str], values: Any, *, colors: Sequence[str] | None = None) -> Figure:
        """Rectangles as large as the values."""
        return self._put("treemap", {"values": values}, {"names": [str(n) for n in names], "colors": colors})

    def sunburst(self, names: Sequence[str], parents: Sequence[str | None], values: Any) -> Figure:
        """Rings of a hierarchy. `parents` holds the name of the outer row's
        parent, or None at the center. Names must be unique."""
        names = [str(n) for n in names]
        known = {name: i for i, name in enumerate(names)}
        if len(known) != len(names):
            raise ValueError("Expected unique names")
        missing = [p for p in parents if p is not None and str(p) not in known]
        if missing:
            raise ValueError(f"Unknown parent {missing[0]!r}")
        rows = [None if p is None else known[str(p)] for p in parents]
        return self._put("sunburst", {"values": values}, {"names": names, "parents": rows})

    def sankey(self, flows: Iterable[tuple[Any, Any, float]], *, colors: Sequence[str] | None = None) -> Figure:
        """Flows as (from, to, value)."""
        flows = [(str(a), str(b), float(value)) for a, b, value in flows]
        names = list(dict.fromkeys(name for a, b, _ in flows for name in (a, b)))
        links = [[names.index(a), names.index(b)] for a, b, _ in flows]
        options = {"names": names, "links": links, "colors": colors}
        return self._put("sankey", {"values": [value for *_, value in flows]}, options)

    def candlestick(
        self,
        x: Any,
        open: Any,
        high: Any,
        low: Any,
        close: Any,
        *,
        up: str | None = None,
        down: str | None = None,
        data: Table | None = None,
    ) -> Figure:
        """Prices over time."""
        columns = {"x": x, "open": open, "high": high, "low": low, "close": close}
        return self._put("candlestick", columns, {"up": up, "down": down}, data=data, axes={"x": "x"})

    def gantt(
        self,
        names: Sequence[str],
        start: Any,
        end: Any,
        *,
        links: Sequence[Sequence[int]] = (),
        colors: Sequence[str] | None = None,
    ) -> Figure:
        """Tasks from `start` to `end`, which can be dates. `links` holds pairs
        of task numbers where the second one waits for the first."""
        options = {"names": [str(n) for n in names], "links": [list(p) for p in links], "colors": colors}
        return self._put("gantt", {"start": start, "end": end}, options, axes={"start": "x", "end": "x"})

    def dendrogram(
        self, rows: Any, names: Sequence[str] | None = None, *, linkage: str = "ward", cut: float | None = None
    ) -> Figure:
        """A cluster tree of the rows of a table. `linkage` is `single`,
        `complete`, `average` or `ward`."""
        rows = _array(rows, "rows", 2)
        names = [str(n) for n in (names if names is not None else range(len(rows)))]
        options = {"names": names, "linkage": linkage, "cut": cut}
        return self._put("dendrogram", {"values": _numbers(rows, "rows", 2)}, options)

    def network(
        self,
        links: Iterable[tuple[Any, Any]],
        *,
        weights: Any = None,
        sizes: Mapping[Any, float] | None = None,
        colors: Mapping[Any, str] | None = None,
        directed: bool = False,
        **style: Any,
    ) -> Figure:
        """Nodes and links as pairs of names. `sizes` and `colors` map names."""
        links = [(str(a), str(b)) for a, b in links]
        names = list(dict.fromkeys(name for pair in links for name in pair))
        options: dict[str, Any] = {
            "names": names,
            "links": [[names.index(a), names.index(b)] for a, b in links],
            "directed": directed,
            **style,
        }
        columns = {"weights": weights}
        if sizes is not None:
            given = {str(k): v for k, v in sizes.items()}
            columns["sizes"] = [given.get(name, 14.0) for name in names]
        if colors is not None:
            shades = {str(k): v for k, v in colors.items()}
            options["colors"] = [shades.get(name, "#64748b") for name in names]
        return self._put("network", columns, options)

    def gauge(
        self,
        value: float,
        *,
        limits: Sequence[float] = (0.0, 100.0),
        bands: Sequence[tuple[float, str]] = (),
        text: str | None = None,
    ) -> Figure:
        """A needle on a half circle. `bands` holds pairs of an end and a color."""
        options = {"value": value, "limits": list(limits), "bands": [list(b) for b in bands], "text": text}
        return self._put("gauge", {}, options)

    # Three dimensions. `camera=(azimuth, elevation)` of the figure turns them.

    def surface(
        self,
        z: Any,
        x: Any = None,
        y: Any = None,
        *,
        style: str = "shaded",
        colors: str | Sequence[str] | None = None,
        alpha: float | None = None,
    ) -> Figure:
        """Heights on a grid, `shaded`, as `mesh` or as `wireframe`."""
        return self._grid("surface", z, x, y, {"style": style, "colors": colors, "alpha": alpha})

    def scatter3d(
        self,
        x: Any,
        y: Any,
        z: Any,
        *,
        values: Any = None,
        colors: str | Sequence[str] | None = None,
        data: Table | None = None,
        **style: Any,
    ) -> Figure:
        columns = {"x": x, "y": y, "z": z, "values": values}
        return self._put("scatter3", columns, {"colors": colors, **style}, data=data)

    def line3d(self, x: Any, y: Any, z: Any, *, data: Table | None = None, **style: Any) -> Figure:
        return self._put("line3", {"x": x, "y": y, "z": z}, style, data=data)

    def mesh3d(
        self,
        x: Any,
        y: Any,
        z: Any,
        *,
        triangles: Any = None,
        color: str | None = None,
        colors: str | Sequence[str] | None = None,
    ) -> Figure:
        """A triangle mesh. Without `triangles`, points are joined in the XY plane."""
        columns = {"x": x, "y": y, "z": z, "triangles": _faces(triangles)}
        return self._put("mesh3", columns, {"color": color, "colors": colors})

    def bar3d(
        self, z: Any, rows: Sequence[Any], columns: Sequence[Any], *, colors: str | Sequence[str] | None = None
    ) -> Figure:
        """Bars on a grid of named rows and columns."""
        options = {"rows": [str(v) for v in rows], "columns": [str(v) for v in columns], "colors": colors}
        return self._put("bar3", {"z": _numbers(z, "z", 2)}, options)

    def isosurface(self, values: Any, level: float, x: Any = None, y: Any = None, z: Any = None, **style: Any) -> Figure:
        """The surface where a volume with the axes X, Y and Z reaches `level`."""
        volume = _array(values, "values", 3)
        given = zip((x, y, z), volume.shape)
        axes = [np.arange(count) if axis is None else axis for axis, count in given]
        columns = {"x": axes[0], "y": axes[1], "z": axes[2], "values": _numbers(volume, "values", 3)}
        return self._put("isosurface", columns, {"level": level, **style})

    # Notes

    def _at(self, axis: str, value: Any) -> float:
        """A position given as a number, a date or the name of a category."""
        own = self._chart[axis]
        if isinstance(value, str):
            if value not in own.get("categories", []):
                raise ValueError(f"The {axis} axis has no category {value!r}")
            return float(own["categories"].index(value))
        array = np.atleast_1d(np.asarray(value))
        if _is_time(array):
            return float(_seconds(array)[0])
        return float(value)

    def _note(self, kind: str, options: dict[str, Any]) -> Figure:
        layer = {"kind": kind, **_set(**options)}
        _native.check(_dump({**self._chart, "layers": [layer]}), [])
        self._layers.append(layer)
        return self

    def text(
        self,
        x: Any,
        y: Any,
        text: str,
        *,
        fraction: bool = False,
        size: float | None = None,
        color: str | None = None,
        background: str | None = None,
        anchor: Sequence[float] = (0.5, 0.5),
        rotation: float = 0.0,
        offset: Sequence[float] = (0.0, 0.0),
    ) -> Figure:
        """Text at a position, or with `fraction` at a part of the plot from its
        lower left corner. `$x_1^2$` writes formulas."""
        at = [float(x), float(y)] if fraction else [self._at("x", x), self._at("y", y)]
        options = {
            "text": text,
            "at": at,
            "fraction": fraction,
            "size": size,
            "color": color,
            "background": background,
            "anchor": list(anchor),
            "rotation": rotation,
            "offset": list(offset),
        }
        return self._note("text", options)

    def arrow(self, start: Sequence[Any], end: Sequence[Any], text: str | None = None, **style: Any) -> Figure:
        """An arrow with an optional text at its start."""
        points = [[self._at("x", x), self._at("y", y)] for x, y in (start, end)]
        return self._note("arrow", {"from": points[0], "to": points[1], "text": text, **style})

    def hline(self, y: Any, **style: Any) -> Figure:
        """A line across the plot."""
        return self._note("hline", {"at": self._at("y", y), **style})

    def vline(self, x: Any, **style: Any) -> Figure:
        return self._note("vline", {"at": self._at("x", x), **style})

    def hspan(self, low: Any, high: Any, **style: Any) -> Figure:
        """A shaded range across the plot."""
        return self._note("hspan", {"from": self._at("y", low), "to": self._at("y", high), **style})

    def vspan(self, low: Any, high: Any, **style: Any) -> Figure:
        return self._note("vspan", {"from": self._at("x", low), "to": self._at("x", high), **style})

    def inset(self, figure: Figure, left: float, top: float, width: float, height: float) -> Figure:
        """Place another figure on top. The numbers are parts of this figure."""
        if not isinstance(figure, Figure) or figure is self:
            raise ValueError("Expected another figure")
        self._insets.append(([left, top, width, height], figure))
        try:
            self._render("svg")
        except ValueError:
            self._insets.pop()
            raise
        return self

    # Changes

    def add(
        self,
        x: Any,
        y: Any,
        *,
        name: str = "",
        color: str | None = None,
        line_width: float | None = None,
        x_err: Any = None,
        y_err: Any = None,
    ) -> Figure:
        """Another series of the kind that `carbonplot.plot` was called with."""
        if self._repeat is None:
            raise ValueError("Only figures made by plot() accept more series")
        kind = self._repeat["kind"]
        before = copy.deepcopy((self._chart, len(self._layers)))
        style = _set(name=name or None, color=color, width=line_width)
        errors = {"x_err": x_err, "y_err": y_err}
        try:
            if kind == "bar":
                if x_err is not None:
                    raise ValueError("Bars accept y_err only")
                style.pop("width", None)
                self.bar(x, y, y_err=y_err, **style)
            elif kind in ("line", "line_markers"):
                self.line(x, y, markers=kind == "line_markers", **errors, **style)
            else:
                style.pop("width", None)
                self.scatter(x, y, **errors, **style)
                if kind == "scatter_fit":
                    self.fit(x, y, color=color or "previous", width=line_width)
        except ValueError:
            self._chart, count = before
            del self._layers[count:]
            raise
        return self

    def extend(self, layer: int = -1, *, limit: int | None = None, **samples: Any) -> Figure:
        """Add samples to the end of a layer: `fig.extend(x=[3], y=[1])`.

        `limit` keeps the newest samples only, for a moving window.
        """
        own = dict(self._layers[layer])
        for key, value in samples.items():
            if not isinstance(own.get(key), np.ndarray):
                raise ValueError(f"The layer has no column {key!r}")
            added = _array(np.atleast_1d(value), key)
            added = _seconds(added) if _is_time(added) else _numbers(added, key)
            joined = np.concatenate([own[key], added])
            own[key] = joined[-limit:] if limit else joined
        _native.check(*_split({**self._chart, "layers": [own]}))
        self._layers[layer] = own
        return self

    def _spec(self) -> dict[str, Any]:
        chart = {**self._chart, "layers": self._layers}
        if self._insets:
            chart["insets"] = [{"at": at, "chart": _unsized(own)} for at, own in self._insets]
        return chart

    def _page(self) -> tuple[dict[str, Any], list[np.ndarray]]:
        columns: list[np.ndarray] = []
        return _refer(self._spec(), columns), columns

    def _title(self) -> str:
        return self._chart["title"]

    def _size(self) -> tuple[int, int]:
        width, height = self._chart["size"]
        return width, height


def _unsized(figure: Figure) -> dict[str, Any]:
    chart = figure._spec()
    chart.pop("size")
    return chart


class Page(Output):
    """Several figures on one page. Made by `carbonplot.grid`."""

    def __init__(self, spec: dict[str, Any], font: bytes | None, title: str) -> None:
        self._spec = spec
        self._font = font
        self._name = title

    def _page(self) -> tuple[dict[str, Any], list[np.ndarray]]:
        columns: list[np.ndarray] = []
        return _refer(self._spec, columns), columns

    def _title(self) -> str:
        return self._name

    def _size(self) -> tuple[int, int]:
        width, height = self._spec["size"]
        return width, height


def grid(
    figures: Sequence[Figure],
    *,
    columns: int = 2,
    size: Sequence[int] = (1200, 800),
    widths: Sequence[float] | None = None,
    heights: Sequence[float] | None = None,
    cells: Sequence[Sequence[int]] | None = None,
) -> Page:
    """Place figures on one page, left to right and then down.

    `widths` and `heights` are relative sizes of columns and rows. `cells`
    places each figure at (column, row) or (column, row, columns, rows).
    """
    if not all(isinstance(figure, Figure) for figure in figures):
        raise ValueError("A grid holds figures and cannot contain another grid")
    charts = [_unsized(figure) for figure in figures]
    if cells is not None:
        if len(cells) != len(charts):
            raise ValueError("Expected one cell per figure")
        for chart, cell in zip(charts, cells):
            chart["cell"] = [*cell, 1, 1][:4] if len(cell) == 2 else list(cell)
    spec = _set(charts=charts, columns=columns, size=list(size), widths=widths, heights=heights)
    fonts = [figure._font for figure in figures]
    titles = ", ".join(figure._title() for figure in figures if figure._title())
    page = Page(copy.deepcopy(spec), fonts[0] if fonts else None, titles)
    page._render("svg")
    return page


_LEGENDS = ("auto", "top_right", "top_left", "bottom_right", "bottom_left", "outside_right", "hidden")


def _refer(value: Any, columns: list[np.ndarray]) -> Any:
    """Copy a chart with its arrays moved into `columns`."""
    if isinstance(value, np.ndarray):
        columns.append(value)
        return {"$column": len(columns) - 1}
    if isinstance(value, dict):
        return {k: _refer(v, columns) for k, v in value.items()}
    if isinstance(value, list) and value and isinstance(value[0], dict):
        return [_refer(v, columns) for v in value]
    return value


def _split(chart: dict[str, Any]) -> tuple[str, list[np.ndarray]]:
    columns: list[np.ndarray] = []
    return _dump(_refer(chart, columns)), columns


def _faces(triangles: Any) -> np.ndarray | None:
    if triangles is None:
        return None
    faces = np.asarray(triangles)
    if faces.ndim != 2 or faces.shape[1] != 3:
        raise ValueError("Expected triangles with three point numbers per row")
    return faces.ravel()


def _respond(numerator: Any, denominator: Any, omega: Any) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    top, bottom = [float(c) for c in numerator], [float(c) for c in denominator]
    if omega is None:
        omega = _native.corner_frequencies(top, bottom)
    omega = _numbers(omega, "omega")
    return omega, *_native.response(top, bottom, omega)


_fonts: dict[str, bytes] = {}


def _load_font(path: str | os.PathLike[str] | None) -> bytes | None:
    """The given font, a common system font, or None for the built-in one."""
    if path is not None:
        return Path(path).read_bytes()
    if "" not in _fonts:
        windows = os.environ.get("WINDIR", "C:/Windows")
        candidates = [
            f"{windows}/Fonts/segoeui.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ]
        _fonts[""] = b""
        for candidate in candidates:
            try:
                _fonts[""] = Path(candidate).read_bytes()
                break
            except OSError:
                continue
    return _fonts[""] or None
