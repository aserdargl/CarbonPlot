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

`plot` takes `x_err` and `y_err` for error bars and `x_scale="log"` or `y_scale="log"` for logarithmic axes. NaN breaks a line and is left out of statistics.

The legend moves to the spot that covers the least data. When every spot covers some, `legend="outside_right"` places it beside the plot. `top_right`, `top_left`, `bottom_right` and `bottom_left` fix a corner, and `hidden` leaves it out.

Text uses a common system font. Pass `font="path/to/font.ttf"` to choose one, which is required when none is found.
