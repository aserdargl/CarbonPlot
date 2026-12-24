"""Web pages with interactive charts."""

from __future__ import annotations

import base64
import gzip
import html
import json
import struct
from functools import cache
from importlib import resources

import numpy as np


@cache
def _asset(name: str) -> bytes:
    try:
        return resources.files(__package__).joinpath("web", name).read_bytes()
    except FileNotFoundError as error:
        raise RuntimeError(
            "This build has no browser module. Run tools/build_web.py and install the package again"
        ) from error


def pack(page: str, columns: list[np.ndarray]) -> bytes:
    """The binary chart form that `PageSpec::from_bytes` reads."""
    counts = json.dumps([len(column) for column in columns])
    header = f'{{"page":{page},"columns":{counts}}}'.encode()
    start = struct.pack("<I", len(header)) + header
    start += bytes(-len(start) % 8)
    return start + b"".join(column.astype("<f8").tobytes() for column in columns)


def _text(data: bytes) -> str:
    return base64.b64encode(data).decode()


def document(page: str, columns: list[np.ndarray], title: str, link: str | None, responsive: bool) -> str:
    chart = _text(gzip.compress(pack(page, columns), 6, mtime=0))
    module = _text(_asset("carbonplot.wasm.gz"))
    script = _asset("carbonplot.js").decode()
    label = f"Chart: {title}" if title else "Interactive chart"
    # "<" could end the script element from inside a text.
    options = json.dumps({"link": link, "responsive": responsive, "label": label}).replace("<", "\\u003c")
    return f"""<!DOCTYPE html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>{html.escape(title or "Chart")}</title>
<body style="margin:8px">
<main id="chart"></main>
<script type="module">
{script}
const unpack = async (text) => {{
  const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
  const stream = new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}};
const place = document.getElementById("chart");
try {{
  const [module, chart] = await Promise.all(["{module}", "{chart}"].map(unpack));
  globalThis.view = (await load(module)).mount(place, chart, {options});
}} catch (error) {{
  place.textContent = `The chart could not be shown: ${{error.message}}`;
}}
</script>
"""
