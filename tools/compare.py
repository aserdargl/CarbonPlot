"""Compare the time and file size of CarbonPlot, Matplotlib and Plotly.

    python tools/compare.py

Each case makes a new figure and its output. The table shows the median of
several runs. Libraries that are not installed are left out.
"""

import io
import statistics
import time

import numpy as np

import carbonplot as cp

SIZE = (960, 600)


def data(count):
    r = np.random.default_rng(1)
    x = np.linspace(0, 100, count)
    return x, np.sin(x) + r.normal(0, 0.2, count), r.normal(size=count), r.normal(size=count)


def carbonplot(kind, count, format):
    x, y, a, b = data(count)
    draw = {
        "line": lambda: cp.Figure(size=SIZE).line(x, y),
        "scatter": lambda: cp.Figure(size=SIZE).scatter(a, b),
        "heatmap": lambda: cp.Figure(size=SIZE).heatmap(y.reshape(int(count**0.5), -1)),
    }[kind]
    return lambda: draw()._render(format)


def matplotlib(kind, count, format):
    from matplotlib.figure import Figure

    x, y, a, b = data(count)

    def draw():
        figure = Figure(figsize=(9.6, 6), dpi=100)
        axes = figure.add_subplot()
        if kind == "line":
            axes.plot(x, y)
        elif kind == "scatter":
            axes.plot(a, b, "o", markersize=5)
        else:
            axes.imshow(y.reshape(int(count**0.5), -1), aspect="auto", origin="lower")
        axes.grid(kind != "heatmap")
        out = io.BytesIO()
        figure.savefig(out, format=format)
        return out.getvalue()

    return draw


def plotly(kind, count, format):
    import plotly.graph_objects as go

    x, y, a, b = data(count)
    trace = {
        "line": lambda: go.Scatter(x=x, y=y, mode="lines"),
        "scatter": lambda: go.Scatter(x=a, y=b, mode="markers"),
        "heatmap": lambda: go.Heatmap(z=y.reshape(int(count**0.5), -1)),
    }[kind]
    return lambda: go.Figure(trace()).to_image(format=format, width=SIZE[0], height=SIZE[1])


def main():
    print("| Chart | Output | Library | Time (ms) | Size (kB) |")
    print("| --- | --- | --- | ---: | ---: |")
    for kind, count, format in [
        ("line", 1_000, "png"),
        ("line", 1_000_000, "png"),
        ("line", 100_000, "svg"),
        ("scatter", 1_000, "png"),
        ("scatter", 100_000, "png"),
        ("scatter", 1_000_000, "png"),
        ("scatter", 10_000, "pdf"),
        ("heatmap", 1_000_000, "png"),
    ]:
        for library in (carbonplot, matplotlib, plotly):
            try:
                draw = library(kind, count, format)
                output = draw()
            except (ImportError, ValueError, RuntimeError):
                continue
            times = []
            while len(times) < 3 or (sum(times) < 1 and len(times) < 30):
                start = time.perf_counter()
                draw()
                times.append(time.perf_counter() - start)
            name, middle = library.__name__, statistics.median(times) * 1000
            print(f"| {kind}, {count:,} | {format} | {name} | {middle:.1f} | {len(output) / 1000:.0f} |", flush=True)


if __name__ == "__main__":
    main()
