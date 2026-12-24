# carbonplot for Python

Fast, light scientific charts. One small wheel that needs only NumPy draws more than 60 kinds of charts as PNG, SVG, PDF and interactive HTML.

```python
import numpy as np
import carbonplot as cp

t = np.linspace(0, 10, 500)
fig = cp.Figure("Waves", x_label="Time (s)", y_label="U (V)")
fig.line(t, np.sin(t), name="sin").line(t, np.cos(t), name="cos", dash="dashed")
fig.hline(0.5, text="limit")
fig.save("waves.png")
```

`Figure` has a method for each chart type. Methods return the figure, so calls can follow each other and layers can share a chart.

| Group | Methods |
|---|---|
| Lines and bars | `line` `scatter` `area` `band` `step` `stem` `errorbar` `stacked_area` `bar` `waterfall` `fit` |
| Statistics | `histogram` `kde` `ecdf` `qq` `box` `violin` `mean` `strip` `swarm` `ridgeline` `histogram2d` `hexbin` `density2d` `correlation` `matrix` |
| Fields | `heatmap` `contour` `tricontour` `trimesh` `quiver` `streamlines` `spectrogram` `cascade` |
| Special axes | `polar` `ternary` `radar` `smith` `wind_rose` `nyquist` |
| Shares and flows | `pie` `treemap` `sunburst` `sankey` `network` `dendrogram` `gantt` `candlestick` `gauge` |
| Three dimensions | `surface` `scatter3d` `line3d` `mesh3d` `bar3d` `isosurface` |
| Notes | `text` `arrow` `hline` `vline` `hspan` `vspan` `inset` |

`cp.bode`, `cp.joint` and `cp.grid` make pages of several charts. [examples/gallery.py](https://github.com/aserdargl/CarbonPlot/blob/master/examples/gallery.py) has a short example of every type.

## Data

Columns can be arrays, lists, or names of columns in `data`, which can be a dict or a pandas or Polars data frame.

```python
fig.line("time", "voltage", data=frame)
fig.box("yield", by="catalyst", data=frame)
```

Dates and names work as X values. NaN breaks a line and is left out of statistics. A mistake raises `ValueError` and leaves the figure unchanged.

A line or scatter chart of a million points takes about 40 ms. `fig.extend(x=[3], y=[1], limit=1000)` adds live samples and keeps the newest 1000.

## Style

- `theme="dark"`, another name from `cp.THEMES`, or a mapping such as `{"base": "dark", "tick_size": 12}`.
- `color`, `width`, `dash`, `alpha`, `marker` and `marker_size` on each layer.
- `colors` takes a name from `cp.COLOR_RAMPS` or a list of `#rrggbb` colors.
- `fig.axis("y", scale="log", limits=(1, 100), invert=True, format="si", ticks=[...], labels=[...])`. Scales are `linear`, `log` and `symlog`.
- `axis="right"` puts a layer on a second Y axis.
- `$x_1^2$` in a text writes subscripts and superscripts.

The legend moves to the spot that covers the least data. `legend="outside_right"` places it beside the plot, `top_right` and the other corners fix it, and `hidden` leaves it out.

Text uses a common system font, or a built-in one when none is found. Pass `font="path/to/font.ttf"` to choose one, for example to get the same picture on every computer.

## Interactive charts

`fig.show()` opens the chart in the web browser on every system. `fig.save("chart.html")` and `fig.to_html()` make a page that works without a network. In Jupyter, a figure shows itself as SVG and `fig.interactive()` as a chart to zoom, pan and turn.

## One call

`plot`, `summary`, `heatmap` and `contour` make a figure in one call. `Figure.add` adds more series to a `plot`.

```python
cp.plot([0, 1, 2], [0, 1, 4], kind="scatter_fit", title="Fit").save("fit.svg")
```

`cp.fit(x, y, "exponential")` returns the equation, R², parameters and curve of a fit.

## Build from source

```sh
rustup target add wasm32-unknown-unknown
python tools/build_web.py
python -m pip install ./crates/carbonplot-plot
```

Without the second step everything but interactive HTML works.
