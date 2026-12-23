# Contributing to CarbonPlot

Use stable Rust with rustfmt and Clippy. Run commands at the workspace root. The Python adapter needs a compatible CPython installation.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo doc --locked --workspace --no-deps
cargo run --locked -p carbonplot-core --example science
```

Replace `science` with `xy` for JSON, `layout` for four panels, `scene3d` for a matrix surface or `workbook` for sheet state. To exercise the standalone core, run `cargo test --locked -p carbonplot-core` separately. Workspace builds unify the embedded unit feature through Python.

`cargo bench -p carbonplot-core` and `cargo bench -p carbonplot-headless-2d` compare against the previous local run. Run them before and after a performance-sensitive change.

For Python, build with `cargo build --locked -p carbonplot-py --features extension-module`. Put the extension in `CARBONPLOT_PY_DIR` under the import name `carbonplot_native` and install pytest, NumPy and PyQt6. Use `QT_QPA_PLATFORM=offscreen`. The plotting package is separate: `python -m pip install ./crates/carbonplot-plot`. Its tests are skipped when it is absent. When a public signature changes, update the matching `.pyi` file. Run `python -m pytest tests_py` with a matching frozen reference DLL set via `DATENBURG_EXTENSION`. The [CI workflow](.github/workflows/core.yml) shows the portable subset without private reference binaries.

Keep numerical changes covered by regression tests. Preserve legacy JSON field order and compare against fixed references before changing expected output. Edit catalog data at the source and use the [sync command](docs/MAINTENANCE.tr.md).
