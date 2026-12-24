"""Build the browser module and copy it to the web page and the Python package."""

import gzip
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"
# Bytes of the compressed module. Raise it only for a reason worth the download.
LIMIT = 1_250_000


def main():
    command = ["cargo", "build", "--locked", "--profile", "web", "--target", TARGET, "-p", "carbonplot-web"]
    subprocess.run(command, cwd=ROOT, check=True)
    module = (ROOT / "target" / TARGET / "web/carbonplot_web.wasm").read_bytes()
    packed = gzip.compress(module, 9, mtime=0)
    script = ROOT / "crates/carbonplot-web/js/carbonplot.js"
    package = ROOT / "crates/carbonplot-plot/python/carbonplot/web"
    page = ROOT / "target/site"
    for folder in (package, page):
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copy(script, folder)
    shutil.copy(script.with_name("index.html"), page)
    (package / "carbonplot.wasm.gz").write_bytes(packed)
    (page / "carbonplot.wasm").write_bytes(module)
    print(f"{len(module):,} bytes, {len(packed):,} compressed")
    if len(packed) > LIMIT:
        sys.exit(f"The compressed module is larger than {LIMIT:,} bytes")


if __name__ == "__main__":
    main()
