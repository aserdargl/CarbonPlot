"""One example per chart type.

    python examples/gallery.py [folder]

writes an SVG per example and an index page. A path that ends in .png makes one
picture of all charts instead. The tests draw all of them.
"""

import html
import inspect
import sys
import textwrap
from pathlib import Path

import numpy as np

import carbonplot as cp

EXAMPLES = {}


def example(group):
    def add(make):
        EXAMPLES[make.__name__] = (group, make)
        return make

    return add


def rng():
    return np.random.default_rng(4)


SIZE = (640, 400)
X = np.linspace(0, 10, 60)
CITIES = ["Ankara", "İzmir", "Bursa", "Konya"]


@example("Basic")
def line():
    fig = cp.Figure("Damped waves", x_label="Time (s)", y_label="U (V)", size=SIZE)
    fig.line(X, np.exp(-X / 5) * np.sin(2 * X), name="measured", markers=True)
    return fig.line(X, np.exp(-X / 5), name="$e^{-t/5}$", dash="dashed")


@example("Basic")
def scatter():
    r = rng()
    x, y = r.normal(size=(2, 90))
    fig = cp.Figure("Bubbles", colorbar_label="Distance", size=SIZE)
    return fig.scatter(x, y, sizes=r.uniform(5, 22, 90), values=np.hypot(x, y), colors="viridis", alpha=0.8)


@example("Basic")
def band():
    y = np.sin(X)
    return cp.Figure("Confidence band", size=SIZE).band(X, y - 0.3, y + 0.3, name="95%").line(X, y, name="mean")


@example("Basic")
def area():
    return cp.Figure("Area", size=SIZE).area(X, np.sin(X) + 1.2)


@example("Basic")
def step():
    return cp.Figure("Steps", size=SIZE).step(X[::5], np.round(np.sin(X[::5]) * 3), where="middle")


@example("Basic")
def stem():
    return cp.Figure("Impulse response", size=SIZE).stem(np.arange(20), 0.8 ** np.arange(20) * np.cos(np.arange(20)))


@example("Basic")
def errorbar():
    x = np.arange(8.0)
    fig = cp.Figure("Error bars", size=SIZE).scatter(x, x**1.5, y_err=0.5 + x / 4, marker="square")
    return fig.errorbar(x, x + 1, x_err=np.full(8, 0.2))


@example("Basic")
def stacked_area():
    parts = {name: 1 + i + np.sin(X + i) for i, name in enumerate("ABC")}
    return cp.Figure("Stacked areas", size=SIZE).stacked_area(X, parts)


@example("Basic")
def stream():
    parts = {name: 1.2 + np.sin(X / 2 + 2 * i) for i, name in enumerate("ABCD")}
    return cp.Figure("Streamgraph", size=SIZE).stacked_area(X, parts, mode="stream")


@example("Basic")
def bar():
    values = {"2024": [5, 3, 4, 2], "2025": [6, 4, 3, 3]}
    return cp.Figure("Grouped bars", size=SIZE).bar(CITIES, values, labels=True)


@example("Basic")
def stacked_bar():
    values = {"A": [5, 3, 4, 2], "B": [2, 4, 3, 3], "C": [1, 1, 2, 4]}
    return cp.Figure("Shares", legend="outside_right", size=SIZE).bar(CITIES, values, mode="percent", horizontal=True)


@example("Basic")
def waterfall():
    return cp.Figure("Budget", size=SIZE).waterfall(["Sales", "Service", "Staff", "Tax"], [9, 3, -5, -2])


@example("Basic")
def two_axes_and_dates():
    days = np.arange("2026-01-01", "2026-03-01", dtype="datetime64[D]")
    t = np.arange(len(days))
    fig = cp.Figure("Weather", y_label="°C", y2_label="mm", size=SIZE)
    fig.bar(days, np.maximum(0, 6 * np.sin(t / 5)), axis="right", name="Rain", color="#93c5fd", bar_width=0.8)
    return fig.line(days, t / 4 - 3 + np.sin(t), name="Temperature", color="#dc2626")


@example("Basic")
def notes():
    y = np.sin(X)
    fig = cp.Figure("Notes", size=SIZE).line(X, y)
    fig.vspan(3, 5, color="#f59e0b").hline(0.5, dash="dotted", text="limit")
    fig.arrow((8.5, -0.6), (7.85, 0.95), "maximum")
    return fig.text(0.03, 0.06, "$y = sin(x)$", fraction=True, anchor=(0, 0))


@example("Basic")
def inset():
    fig = cp.Figure("Inset", size=SIZE, legend="hidden").line(X, X**2 + 5 * np.sin(4 * X))
    return fig.inset(cp.Figure(size=(300, 200)).line(X[:15], np.sin(4 * X[:15])), 0.12, 0.14, 0.42, 0.42)


@example("Basic")
def fit():
    r = rng()
    x = np.linspace(0, 10, 30)
    y = 2 * x + 1 + r.normal(0, 2, 30)
    fig = cp.Figure("Linear fit", size=SIZE).scatter(x, y, name="data")
    return fig.fit(x, y, interval=True, equation=True, color="previous")


def samples():
    r = rng()
    return {name: r.normal(i, 1 + i / 4, 60) for i, name in enumerate(["Control", "Low", "High"])}


@example("Statistics")
def box():
    return cp.Figure("Box plot", size=SIZE).box(samples())


@example("Statistics")
def violin():
    return cp.Figure("Violin plot", size=SIZE).violin(samples())


@example("Statistics")
def mean():
    return cp.Figure("Mean and deviation", size=SIZE).mean(samples())


@example("Statistics")
def strip():
    return cp.Figure("Strip plot", size=SIZE).strip(samples())


@example("Statistics")
def swarm():
    return cp.Figure("Beeswarm", size=SIZE).swarm(samples())


@example("Statistics")
def ridgeline():
    return cp.Figure("Ridgeline", size=SIZE).ridgeline(samples())


@example("Statistics")
def histogram():
    return cp.Figure("Histogram", size=SIZE).histogram(samples(), bins=24)


@example("Statistics")
def kde():
    fig = cp.Figure("Density", size=SIZE)
    for name, values in samples().items():
        fig.kde(values, name=name)
    return fig


@example("Statistics")
def ecdf():
    fig = cp.Figure("Cumulative share", size=SIZE)
    for name, values in samples().items():
        fig.ecdf(values, name=name)
    return fig


@example("Statistics")
def qq():
    return cp.Figure("Q-Q plot", size=SIZE).qq(samples()["Low"])


def cloud(count=4000):
    r = rng()
    x = r.normal(size=count)
    return x, 0.6 * x + r.normal(0, 0.7, count)


@example("Statistics")
def histogram2d():
    return cp.Figure("2D histogram", size=SIZE).histogram2d(*cloud(40_000))


@example("Statistics")
def hexbin():
    return cp.Figure("Hexbin", size=SIZE).hexbin(*cloud(), colors="magma")


@example("Statistics")
def density2d():
    return cp.Figure("2D density", size=SIZE).density2d(*cloud(1500))


@example("Statistics")
def correlation():
    r = rng()
    base = r.normal(size=80)
    data = {name: base * w + r.normal(size=80) for name, w in zip("ABCD", (1, 2, -1, 0))}
    return cp.Figure("Correlation", size=(480, 400)).correlation(data)


@example("Statistics")
def matrix():
    return cp.Figure("Confusion matrix", size=(480, 400)).matrix(
        [[50, 3, 2], [4, 41, 5], [1, 6, 44]], ["cat", "dog", "bird"], ["cat", "dog", "bird"], digits=0
    )


@example("Statistics")
def joint():
    return cp.joint(*cloud(800), x_label="X", y_label="Y", size=(660, 660))


def bumps(count=60):
    x = np.linspace(-3, 3, count)
    a, b = np.meshgrid(x, x)
    z = 3 * (1 - a) ** 2 * np.exp(-(a**2) - (b + 1) ** 2)
    return x, z - 10 * (a / 5 - a**3 - b**5) * np.exp(-(a**2) - b**2)


@example("Fields")
def heatmap():
    x, z = bumps()
    return cp.Figure("Heatmap", size=SIZE).heatmap(z, x, x, colors="inferno")


@example("Fields")
def contour():
    x, z = bumps()
    return cp.Figure("Contours", size=SIZE).contour(z, x, x, levels=12, colors="viridis")


@example("Fields")
def tricontour():
    x, y = rng().uniform(-2, 2, (2, 250))
    return cp.Figure("Scattered data", size=SIZE).tricontour(x, y, x * np.exp(-(x**2) - y**2), mesh=True)


@example("Fields")
def trimesh():
    x, y = rng().uniform(0, 1, (2, 80))
    return cp.Figure("Mesh", size=SIZE).trimesh(x, y)


@example("Fields")
def quiver():
    x, y = np.meshgrid(np.linspace(-2, 2, 14), np.linspace(-2, 2, 14))
    return cp.Figure("Vector field", size=(480, 440), equal=True).quiver(x, y, -y, x, colors="viridis")


@example("Fields")
def streamlines():
    axis = np.linspace(-2, 2, 30)
    x, y = np.meshgrid(axis, axis)
    return cp.Figure("Streamlines", size=SIZE).streamlines(axis, axis, 1 - x**2 + y, 1 + x - y**2)


@example("Fields")
def spectrogram():
    t = np.arange(16_000) / 8000
    fig = cp.Figure("Chirp", x_label="Time (s)", y_label="Frequency (Hz)", colorbar_label="dB", size=SIZE)
    return fig.spectrogram(np.sin(2 * np.pi * (200 * t + 700 * t**2)), 8000)


@example("Fields")
def cascade():
    curves = {f"{t} °C": np.exp(-((X - 3 - i / 2) ** 2)) + 0.5 * np.exp(-((X - 7) ** 2)) for i, t in enumerate(range(20, 80, 10))}
    return cp.Figure("Spectra", size=SIZE).cascade(X, curves, shift=(0, 0.4))


@example("Special axes")
def polar():
    angle = np.linspace(0, 2 * np.pi, 300)
    return cp.Figure("Polar", size=(460, 440)).polar(angle, np.abs(np.cos(2 * angle)), shape="area")


@example("Special axes")
def ternary():
    a, b, c = rng().dirichlet((2, 3, 4), 60).T
    return cp.Figure("Ternary", size=(500, 440)).ternary(a, b, c, names=("Sand", "Silt", "Clay"))


@example("Special axes")
def radar():
    axes = ["Speed", "Size", "Types", "Style", "Docs"]
    fig = cp.Figure("Radar", size=(520, 440))
    return fig.radar(axes, [5, 5, 4, 4, 3], name="A").radar(axes, [2, 3, 5, 5, 5], name="B")


@example("Special axes")
def smith():
    w = np.linspace(0.1, 6, 200)
    return cp.Figure("Smith chart", size=(460, 440)).smith(25 + 1j * (w * 30 - 60 / w))


@example("Special axes")
def wind_rose():
    r = rng()
    return cp.Figure("Wind rose", size=(560, 440)).wind_rose(r.normal(220, 50, 900) % 360, r.gamma(3, 2, 900))


@example("Special axes")
def bode():
    return cp.bode([100], [1, 4, 100], title="Second order system", size=(640, 520))


@example("Special axes")
def nyquist():
    return cp.Figure("Nyquist", size=SIZE).nyquist([10], [1, 6, 11, 6])


@example("Shares and flows")
def pie():
    return cp.Figure("Donut", size=(460, 400)).pie(["Solar", "Wind", "Hydro", "Gas"], [30, 25, 15, 30], hole=0.5)


@example("Shares and flows")
def treemap():
    return cp.Figure("Treemap", size=SIZE).treemap(["Core", "Render", "Python", "Web", "Docs", "Tests"], [40, 25, 14, 9, 7, 5])


@example("Shares and flows")
def sunburst():
    names = ["Plants", "Animals", "Trees", "Flowers", "Birds", "Fish"]
    parents = [None, None, "Plants", "Plants", "Animals", "Animals"]
    return cp.Figure("Sunburst", size=(460, 440)).sunburst(names, parents, [5, 4, 3, 2, 2.5, 1.5])


@example("Shares and flows")
def sankey():
    flows = [("Coal", "Power", 5), ("Sun", "Power", 3), ("Power", "Homes", 4), ("Power", "Industry", 4), ("Sun", "Homes", 1)]
    return cp.Figure("Sankey", size=SIZE).sankey(flows)


@example("Shares and flows")
def network():
    links = [("A", "B"), ("A", "C"), ("B", "D"), ("C", "D"), ("D", "E"), ("E", "F"), ("E", "G")]
    return cp.Figure("Network", size=SIZE).network(links, directed=True)


@example("Shares and flows")
def dendrogram():
    r = rng()
    rows = np.vstack([r.normal(i * 4, 1, (4, 3)) for i in range(3)])
    return cp.Figure("Clusters", size=SIZE).dendrogram(rows, [f"s{i}" for i in range(12)], cut=8)


@example("Shares and flows")
def gantt():
    days = np.datetime64("2026-01-05") + np.array([[0, 5], [5, 12], [8, 15], [15, 18]])
    return cp.Figure("Schedule", size=SIZE).gantt(["Plan", "Build", "Test", "Ship"], *days.T, links=[(0, 1), (2, 3)])


@example("Shares and flows")
def candlestick():
    r = rng()
    close = 100 + np.cumsum(r.normal(0, 2, 40))
    start = np.r_[100, close[:-1]]
    high = np.maximum(start, close) + r.uniform(0, 2, 40)
    low = np.minimum(start, close) - r.uniform(0, 2, 40)
    days = np.datetime64("2026-01-01") + np.arange(40)
    return cp.Figure("Prices", size=SIZE).candlestick(days, start, high, low, close)


@example("Shares and flows")
def gauge():
    bands = [(60, "#16a34a"), (85, "#f59e0b"), (100, "#dc2626")]
    return cp.Figure("Load", size=(460, 320)).gauge(72, bands=bands, text="72%")


@example("Three dimensions")
def surface():
    x, z = bumps(40)
    return cp.Figure("Surface", size=(600, 480)).surface(z, x, x, colors="viridis")


@example("Three dimensions")
def wireframe():
    x, z = bumps(28)
    return cp.Figure("Wireframe", size=(600, 480)).surface(z, x, x, style="wireframe")


@example("Three dimensions")
def scatter3d():
    x, y, z = rng().normal(size=(3, 200))
    return cp.Figure("3D points", size=(600, 480)).scatter3d(x, y, z, values=z, colors="plasma")


@example("Three dimensions")
def line3d():
    t = np.linspace(0, 8 * np.pi, 400)
    return cp.Figure("Helix", size=(600, 480)).line3d(np.cos(t), np.sin(t), t)


@example("Three dimensions")
def mesh3d():
    x, y = rng().uniform(-2, 2, (2, 200))
    return cp.Figure("Triangle mesh", size=(600, 480)).mesh3d(x, y, np.exp(-(x**2) - y**2), colors="viridis")


@example("Three dimensions")
def bar3d():
    return cp.Figure("3D bars", size=(600, 480)).bar3d([[3, 5, 2], [4, 2, 6]], ["A", "B"], ["x", "y", "z"])


@example("Three dimensions")
def isosurface():
    axis = np.linspace(-1.6, 1.6, 26)
    x, y, z = np.meshgrid(axis, axis, axis, indexing="ij")
    volume = (np.sqrt(x**2 + y**2) - 1) ** 2 + z**2
    return cp.Figure("Isosurface", size=(600, 480)).isosurface(volume, 0.16, axis, axis, axis)


def sheet(path):
    """All charts on one picture. Needs Pillow."""
    import io

    from PIL import Image

    width, height, columns = 320, 240, 8
    rows = -(-len(EXAMPLES) // columns)
    page = Image.new("RGB", (width * columns, height * rows), "white")
    for i, (_, make) in enumerate(EXAMPLES.values()):
        chart = Image.open(io.BytesIO(make().to_png())).convert("RGB")
        chart.thumbnail((width - 12, height - 12), Image.Resampling.LANCZOS)
        left = i % columns * width + (width - chart.width) // 2
        page.paste(chart, (left, i // columns * height + (height - chart.height) // 2))
    page.save(path, optimize=True)


def main():
    folder = Path(sys.argv[1] if len(sys.argv) > 1 else "gallery")
    if folder.suffix == ".png":
        return sheet(folder)
    folder.mkdir(parents=True, exist_ok=True)
    parts, last = [], None
    for name, (group, make) in EXAMPLES.items():
        make().save(folder / f"{name}.svg")
        if group != last:
            parts.append(f"<h2>{group}</h2>")
            last = group
        body = inspect.getsource(make).split("\n", 2)[2]
        code = html.escape(textwrap.dedent(body))
        parts.append(
            f'<figure id="{name}"><img src="{name}.svg" alt="{name.replace("_", " ")} chart" loading="lazy">'
            f"<details><summary>{name}</summary><pre>{code}</pre></details></figure>"
        )
    style = (
        "body{font:16px/1.5 system-ui,sans-serif;max-width:1400px;margin:2rem auto;padding:0 1rem}"
        "figure{display:inline-block;vertical-align:top;width:min(440px,100%);margin:0 1rem 1.5rem 0}"
        "img{width:100%;height:auto}pre{overflow:auto;font-size:13px}summary{cursor:pointer}"
    )
    page = (
        '<!DOCTYPE html><html lang="en"><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width"><title>CarbonPlot gallery</title>'
        f"<style>{style}</style><h1>CarbonPlot gallery</h1>{''.join(parts)}</html>"
    )
    (folder / "index.html").write_text(page, "utf-8")
    print(f"{len(EXAMPLES)} charts in {folder}")


if __name__ == "__main__":
    main()
