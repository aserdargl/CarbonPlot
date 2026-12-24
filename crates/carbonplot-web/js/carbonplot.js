/**
 * Interactive CarbonPlot charts.
 *
 *   import { load } from "./carbonplot.js";
 *   const carbonplot = await load("./carbonplot.wasm");
 *   const view = carbonplot.mount(element, { layers: [
 *     { kind: "line", x: [0, 1, 2], y: [1, 3, 2], name: "A" } ] });
 *
 * Wheel or pinch zooms, dragging pans or turns a 3D chart, Shift and drag
 * zooms to a rectangle and a double click resets. With the focus on a chart,
 * the arrow keys, + and - move it and 0 resets it.
 */

const COLUMN = "$column";

/** Move number arrays of a chart into binary columns. */
export function encode(chart) {
  const columns = [];
  const walk = (value) => {
    const typed = ArrayBuffer.isView(value) && !(value instanceof DataView);
    if (typed) {
      columns.push(Float64Array.from(value, Number));
      return { [COLUMN]: columns.length - 1 };
    }
    if (Array.isArray(value)) return value.map((item) => walk(item));
    if (value && typeof value === "object") {
      return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, walk(v)]));
    }
    return value;
  };
  const page = walk(chart);
  const header = new TextEncoder().encode(
    JSON.stringify({ page, columns: columns.map((c) => c.length) }),
  );
  const start = Math.ceil((4 + header.length) / 8) * 8;
  const total = columns.reduce((sum, c) => sum + c.byteLength, start);
  const bytes = new Uint8Array(total);
  new DataView(bytes.buffer).setUint32(0, header.length, true);
  bytes.set(header, 4);
  let at = start;
  for (const column of columns) {
    bytes.set(new Uint8Array(column.buffer), at);
    at += column.byteLength;
  }
  return bytes;
}

/** Load the WebAssembly module from a URL, a Response or its bytes. */
export async function load(source) {
  let bytes = source;
  if (typeof source === "string" || source instanceof URL) bytes = await fetch(source);
  if (typeof Response !== "undefined" && bytes instanceof Response) {
    if (!bytes.ok) throw new Error(`Could not load ${bytes.url}: ${bytes.status}`);
    bytes = await bytes.arrayBuffer();
  }
  const { instance } = await WebAssembly.instantiate(bytes, {});
  return new CarbonPlot(instance.exports);
}

export class CarbonPlot {
  constructor(wasm) {
    this.wasm = wasm;
    this.groups = new Map();
  }

  /** Text that the last call left. */
  text() {
    const { memory, cp_text, cp_text_length } = this.wasm;
    const bytes = new Uint8Array(memory.buffer, cp_text(), cp_text_length());
    return new TextDecoder().decode(bytes);
  }

  /** Run `use` with a copy of `bytes` in the module's memory. */
  lend(bytes, use) {
    const { memory, cp_alloc, cp_free } = this.wasm;
    const at = cp_alloc(bytes.length);
    new Uint8Array(memory.buffer, at, bytes.length).set(bytes);
    try {
      return use(at, bytes.length);
    } finally {
      cp_free(at, bytes.length);
    }
  }

  /** Handle of a chart object, its JSON text or its binary form. */
  open(chart) {
    let bytes = chart;
    if (typeof chart === "string") bytes = new TextEncoder().encode(chart);
    else if (!(chart instanceof Uint8Array)) bytes = encode(chart);
    const handle = this.lend(bytes, (at, length) => this.wasm.cp_open(at, length));
    if (!handle) throw new Error(this.text());
    return handle;
  }

  /**
   * Show a chart in an element.
   * `link`: charts with the same text share their X range.
   * `responsive`: follow the width of the element.
   */
  mount(element, chart, options = {}) {
    return new ChartView(this, element, chart, options);
  }
}

export class ChartView {
  constructor(owner, element, chart, { link = null, responsive = false, label } = {}) {
    this.owner = owner;
    this.handle = owner.open(chart);
    this.link = link;
    this.pointers = new Map();
    this.box = null;
    this.frame = 0;

    const root = document.createElement("div");
    root.style.cssText = "position:relative;display:inline-block;max-width:100%";
    const canvas = document.createElement("canvas");
    canvas.tabIndex = 0;
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", label ?? this.title(chart));
    canvas.style.cssText = "display:block;touch-action:none;cursor:crosshair";
    const tip = document.createElement("div");
    tip.setAttribute("role", "status");
    tip.style.cssText =
      "position:absolute;pointer-events:none;visibility:hidden;white-space:pre;" +
      "font:12px/1.45 system-ui,sans-serif;padding:5px 8px;border-radius:5px;" +
      "background:#111827ee;color:#f9fafb;z-index:1;left:0;top:0";
    const frame = document.createElement("div");
    frame.style.cssText =
      "position:absolute;pointer-events:none;visibility:hidden;" +
      "border:1px solid #2563eb;background:#2563eb22;left:0;top:0";
    root.append(canvas, frame, tip);
    element.append(root);
    Object.assign(this, { root, canvas, tip, selection: frame });
    this.context = canvas.getContext("2d");

    this.abort = new AbortController();
    const on = (type, act, extra) =>
      canvas.addEventListener(type, act.bind(this), { signal: this.abort.signal, ...extra });
    on("wheel", this.onWheel, { passive: false });
    on("pointerdown", this.onDown);
    on("pointermove", this.onMove);
    on("pointerup", this.onUp);
    on("pointercancel", this.onUp);
    on("pointerleave", this.hideTip);
    on("dblclick", this.reset);
    on("keydown", this.onKey);
    if (link !== null) {
      const group = owner.groups.get(link) ?? new Set();
      owner.groups.set(link, group.add(this));
    }
    if (responsive) {
      const { width, height } = this.size();
      const ratio = height / width;
      this.observer = new ResizeObserver(([entry]) => {
        const next = Math.max(200, Math.round(entry.contentRect.width));
        if (next !== this.size().width) this.resize(next, Math.max(150, Math.round(next * ratio)));
      });
      root.style.display = "block";
      this.observer.observe(element);
    }
    this.draw();
  }

  title(chart) {
    const title = chart?.title ?? chart?.charts?.map((c) => c.title).filter(Boolean).join(", ");
    return title ? `Chart: ${title}` : "Interactive chart";
  }

  size() {
    const { cp_page_size } = this.owner.wasm;
    return { width: cp_page_size(this.handle, 0), height: cp_page_size(this.handle, 1) };
  }

  /** Throw the text of a failed call and pass on other results. */
  check(result) {
    if (result === -2) throw new Error(this.owner.text());
    return result;
  }

  draw() {
    const { wasm } = this.owner;
    const { width, height } = this.size();
    const scale = Math.min(window.devicePixelRatio || 1, 3);
    const at = wasm.cp_render(this.handle, scale);
    if (!at) throw new Error(this.owner.text());
    const [w, h] = [wasm.cp_image_size(this.handle, 0), wasm.cp_image_size(this.handle, 1)];
    if (this.canvas.width !== w || this.canvas.height !== h) {
      Object.assign(this.canvas, { width: w, height: h });
      Object.assign(this.canvas.style, { width: `${width}px`, height: `${height}px` });
    }
    const pixels = new Uint8ClampedArray(wasm.memory.buffer, at, w * h * 4);
    this.context.putImageData(new ImageData(pixels, w, h), 0, 0);
  }

  /** Draw once before the next screen update. */
  schedule() {
    this.frame ||= requestAnimationFrame(() => {
      this.frame = 0;
      if (this.handle) this.draw();
    });
  }

  /** Redraw after the range of one chart changed and pass it to linked charts. */
  changed(chart) {
    if (this.check(chart) < 0) return;
    this.schedule();
    const { cp_view_edge, cp_set_view } = this.owner.wasm;
    const [low, high] = [0, 1].map((edge) => cp_view_edge(this.handle, chart, edge));
    for (const other of this.owner.groups.get(this.link) ?? []) {
      if (other !== this) {
        cp_set_view(other.handle, 0, low, high, NaN, NaN);
        other.schedule();
      }
    }
  }

  point(event) {
    const { left, top, width, height } = this.canvas.getBoundingClientRect();
    const size = this.size();
    return [
      ((event.clientX - left) / width) * size.width,
      ((event.clientY - top) / height) * size.height,
    ];
  }

  onWheel(event) {
    event.preventDefault();
    this.hideTip();
    const step = event.deltaMode === 1 ? 40 : 1;
    this.changed(this.owner.wasm.cp_wheel(this.handle, ...this.point(event), event.deltaY * step));
  }

  onDown(event) {
    if (event.button !== 0) return;
    this.canvas.setPointerCapture(event.pointerId);
    const at = this.point(event);
    this.pointers.set(event.pointerId, at);
    this.hideTip();
    if (event.shiftKey) this.box = [at, at];
    else this.owner.wasm.cp_press(this.handle, ...at);
  }

  onMove(event) {
    const at = this.point(event);
    if (!this.pointers.has(event.pointerId)) return this.showTip(at);
    const before = [...this.pointers.values()];
    this.pointers.set(event.pointerId, at);
    if (before.length === 2) {
      const after = [...this.pointers.values()];
      const spread = ([a, b]) => Math.hypot(a[0] - b[0], a[1] - b[1]);
      const center = [0, 1].map((i) => (after[0][i] + after[1][i]) / 2);
      const delta = (spread(before) - spread(after)) * 4;
      this.changed(this.owner.wasm.cp_wheel(this.handle, ...center, delta));
      this.owner.wasm.cp_press(this.handle, ...at);
    } else if (this.box) {
      this.box[1] = at;
      const [[x0, y0], [x1, y1]] = this.box;
      Object.assign(this.selection.style, {
        visibility: "visible",
        transform: `translate(${Math.min(x0, x1)}px,${Math.min(y0, y1)}px)`,
        width: `${Math.abs(x1 - x0)}px`,
        height: `${Math.abs(y1 - y0)}px`,
      });
    } else {
      this.changed(this.owner.wasm.cp_drag(this.handle, ...at));
    }
  }

  onUp(event) {
    this.pointers.delete(event.pointerId);
    this.owner.wasm.cp_release(this.handle);
    if (this.box) {
      const [from, to] = this.box;
      this.box = null;
      this.selection.style.visibility = "hidden";
      if (Math.abs(from[0] - to[0]) > 4 && Math.abs(from[1] - to[1]) > 4) {
        this.changed(this.owner.wasm.cp_zoom_to(this.handle, ...from, ...to));
      }
    }
  }

  onKey(event) {
    const { cp_wheel, cp_press, cp_drag, cp_release } = this.owner.wasm;
    const { width, height } = this.size();
    const center = [width / 2, height / 2];
    const moves = {
      ArrowLeft: [40, 0],
      ArrowRight: [-40, 0],
      ArrowUp: [0, 40],
      ArrowDown: [0, -40],
    };
    if (event.key in moves) {
      const [dx, dy] = moves[event.key];
      cp_press(this.handle, ...center);
      this.changed(cp_drag(this.handle, center[0] + dx, center[1] + dy));
      cp_release(this.handle);
    } else if (event.key === "+" || event.key === "-") {
      this.changed(cp_wheel(this.handle, ...center, event.key === "+" ? -120 : 120));
    } else if (event.key === "0") {
      this.reset();
    } else {
      return;
    }
    event.preventDefault();
  }

  /** The item under a position in chart pixels, or null. */
  pick(x, y) {
    const length = this.owner.wasm.cp_pick(this.handle, x, y);
    return length ? JSON.parse(this.owner.text()) : null;
  }

  showTip(at) {
    const item = this.pick(...at);
    const values = item && [item.x, item.y].filter(Boolean).join(", ");
    const lines = item && [item.name, values, item.value].filter(Boolean);
    if (!lines?.length) return this.hideTip();
    this.tip.textContent = lines.join("\n");
    const { width } = this.size();
    const { offsetWidth, offsetHeight } = this.tip;
    const left = item.at[0] + 12 + offsetWidth > width ? item.at[0] - 12 - offsetWidth : item.at[0] + 12;
    const top = Math.max(0, item.at[1] - offsetHeight - 8);
    this.tip.style.transform = `translate(${left}px,${top}px)`;
    this.tip.style.visibility = "visible";
    this.canvas.dispatchEvent(new CustomEvent("carbonplot-pick", { detail: item, bubbles: true }));
  }

  hideTip() {
    this.tip.style.visibility = "hidden";
  }

  /** Return to the ranges that the chart started with. */
  reset() {
    this.owner.wasm.cp_reset(this.handle);
    this.schedule();
    for (const other of this.owner.groups.get(this.link) ?? []) {
      this.owner.wasm.cp_reset(other.handle);
      other.schedule();
    }
  }

  resize(width, height) {
    this.check(this.owner.wasm.cp_resize(this.handle, width, height));
    this.schedule();
  }

  /**
   * Add samples such as `{x: [3], y: [1]}` to a layer. `limit` keeps the
   * newest samples only.
   */
  append(samples, { chart = 0, layer = 0, limit = 0 } = {}) {
    const bytes = new TextEncoder().encode(JSON.stringify(samples));
    this.check(
      this.owner.lend(bytes, (at, length) =>
        this.owner.wasm.cp_append(this.handle, chart, layer, at, length, limit),
      ),
    );
    this.schedule();
  }

  toSvg() {
    if (!this.owner.wasm.cp_svg(this.handle)) throw new Error("The chart could not be exported");
    return this.owner.text();
  }

  /** A PNG Blob of the visible chart. */
  toPng() {
    this.draw();
    return new Promise((resolve) => this.canvas.toBlob(resolve, "image/png"));
  }

  destroy() {
    this.abort.abort();
    this.observer?.disconnect();
    cancelAnimationFrame(this.frame);
    this.owner.groups.get(this.link)?.delete(this);
    this.owner.wasm.cp_close(this.handle);
    this.handle = 0;
    this.root.remove();
  }
}
