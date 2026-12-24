# CarbonPlot in the browser

A WebAssembly module of about 1.1 MB (compressed) and one JavaScript file without dependencies.

```sh
rustup target add wasm32-unknown-unknown
python tools/build_web.py
python -m http.server --directory target/site
```

```js
import { load } from "./carbonplot.js";

const carbonplot = await load("./carbonplot.wasm");
const view = carbonplot.mount(document.getElementById("chart"), {
  title: "Waves",
  layers: [{ kind: "line", x: [0, 1, 2], y: [1, 3, 2], name: "A" }],
});
```

| Input | Effect |
|---|---|
| Wheel or pinch | Zoom |
| Drag | Pan, or turn a 3D chart |
| Shift and drag | Zoom to a rectangle |
| Double click or `0` | Reset |
| Arrow keys, `+`, `-` | Pan and zoom |
| Pointer over an item | Its values, also as the event `carbonplot-pick` |

- `mount(element, chart, {link: "time"})` shares the X range between charts with the same text.
- `responsive: true` follows the width of the element.
- `view.append({x: [3], y: [1]}, {limit: 1000})` adds live samples and keeps the newest 1000.
- `view.toSvg()` and `view.toPng()` export, and `view.destroy()` frees the memory.

Typed arrays go to the module as binary data. A chart is the same JSON that [`spec.rs`](../../tools/headless_2d/src/spec.rs) describes.
