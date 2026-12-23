# carbonplot for Python

Draw a chart from NumPy arrays or plain lists and save it as PNG, SVG or PDF.

```python
import numpy as np
import carbonplot as cp

t = np.linspace(0, 10, 500)
fig = cp.plot(t, np.sin(t), name="sin", title="Waves", x_label="Time (s)", y_label="V")
fig.add(t, np.cos(t), name="cos")
fig.save("waves.png")
```

| Function | Chart |
|---|---|
| `plot(x, y, kind="line")` | `line`, `scatter`, `line_markers`, `bar` or `scatter_fit` |
| `summary(groups, kind="box")` | `box`, `violin`, `histogram`, `mean` or `mean_sd` from a dict of names to observations |
| `heatmap(z, x=None, y=None)` | One cell per value |
| `contour(z, x=None, y=None, levels=10)` | Filled contours |
| `grid(figures, columns=2)` | Several figures on one page |

`plot` takes `x_err` and `y_err` for error bars. NaN breaks a line and is left out of statistics.

`x_scale` and `y_scale` accept `log` and `symlog`, which is linear near zero and also shows negative values. A statistical chart or fit on a `log` axis reports zero or negative values as an error. `xlim=(low, high)` and `ylim` fix the visible range.

`heatmap` and `contour` take `colors`: `blues`, `viridis`, `gray`, `red_blue` or a list of `#rrggbb` colors. Figures compare directly when they share `limits` in `heatmap`, or band edges in `contour`, such as `levels=[0, 5, 10]`.

The legend moves to the spot that covers the least data. When every spot covers some, `legend="outside_right"` places it beside the plot. `top_right`, `top_left`, `bottom_right` and `bottom_left` fix a corner, and `hidden` leaves it out.

Text uses a common system font. Pass `font="path/to/font.ttf"` to choose one, which is required when none is found.
