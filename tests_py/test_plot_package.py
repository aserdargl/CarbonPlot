"""The `carbonplot` package: arrays in, image files out."""

import struct

import numpy as np
import pytest

cp = pytest.importorskip("carbonplot")


def png_size(data):
    assert data.startswith(b"\x89PNG\r\n\x1a\n")
    return struct.unpack(">II", data[16:24])


def test_plot_saves_every_format(tmp_path):
    x = np.linspace(0, 1, 50)
    figure = cp.plot(x, x**2, name="first", title="T", x_label="x", y_label="y", size=(400, 300))
    assert figure.add(list(x), [1] * 50, name="second", color="#112233") is figure
    for name, magic in [("a.png", b"\x89PNG"), ("a.SVG", b"<svg"), ("a.pdf", b"%PDF")]:
        path = tmp_path / name
        figure.save(path)
        assert path.read_bytes().startswith(magic)
    svg = figure.to_svg()
    assert "#2563eb" in svg and "#112233" in svg
    assert svg == figure._repr_svg_()
    assert png_size(figure.to_png(scale=2)) == (800, 600)
    with pytest.raises(ValueError, match="png"):
        figure.save(tmp_path / "a.gif")


@pytest.mark.parametrize("kind", ["line", "scatter", "line_markers", "bar", "scatter_fit"])
def test_plot_kinds_gaps_errors_and_log_axes(kind):
    y = np.array([1.0, np.nan, 100.0, 1000.0])
    figure = cp.plot(np.arange(1, 5), y, kind=kind, y_err=y / 2, y_scale="log")
    assert "NaN" not in figure.to_svg()


@pytest.mark.parametrize("kind", ["box", "violin", "histogram", "mean", "mean_sd"])
def test_summary_kinds(kind):
    figure = cp.summary({"A": [1, 2, 3, 9], "B": np.arange(6.0)}, kind=kind)
    assert "#c08a00" in figure.to_svg()


def test_legend_avoids_data_and_accepts_positions():
    def figure(legend="auto"):
        return cp.plot([0, 1], [0, 1], name="rising", legend=legend).to_svg()

    # The line ends in the upper right corner, so the upper left is free.
    assert figure() == figure("top_left") != figure("top_right")
    positions = ["top_right", "top_left", "bottom_right", "bottom_left", "outside_right", "hidden"]
    assert len({figure(position) for position in positions}) == len(positions)
    with pytest.raises(ValueError, match="legend"):
        figure("middle")


def test_fields_accept_any_memory_layout_and_grid_combines():
    z = np.arange(12.0).reshape(3, 4)
    figures = [cp.heatmap(z), cp.heatmap(np.asfortranarray(z)), cp.heatmap(z[::-1][::-1])]
    assert len({f.to_svg() for f in figures}) == 1
    page = cp.grid([figures[0], cp.contour(z, levels=5)], columns=2, size=(800, 400))
    assert png_size(page.to_png()) == (800, 400)
    with pytest.raises(ValueError):
        cp.grid([page])


def test_invalid_input_is_reported_and_leaves_the_figure_unchanged(tmp_path):
    figure = cp.plot([0, 1], [0, 1])
    before = figure.to_svg()
    for call in [
        lambda: figure.add([0, 1], [0]),
        lambda: figure.add([0, 1], [0, 1], color="red"),
        lambda: figure.add([[0, 1]], [0, 1]),
        lambda: cp.plot([0, 1], [0, 1], kind="pie"),
        lambda: cp.plot([], []),
        lambda: cp.summary({}),
        lambda: cp.heatmap([1, 2]),
        lambda: cp.contour([[1, 2]]),
        lambda: cp.plot([0, 1], [0, 1], size=(10, 10)),
        lambda: cp.summary({"a": [1]}).add([0], [0]),
    ]:
        with pytest.raises(ValueError):
            call()
    assert figure.to_svg() == before
    with pytest.raises(FileNotFoundError):
        cp.plot([0, 1], [0, 1], font=tmp_path / "missing.ttf")


def test_stub_matches_the_module():
    import ast
    import inspect
    from pathlib import Path

    stub = Path(__file__).parents[1] / "crates/carbonplot-plot/carbonplot.pyi"
    tree = ast.parse(stub.read_text("utf-8"))
    functions = {n.name: n for n in tree.body if isinstance(n, ast.FunctionDef)}
    assert set(functions) | {"Figure"} == {n for n in dir(cp) if not n.startswith("_")} - {"carbonplot"}
    methods = next(n for n in tree.body if isinstance(n, ast.ClassDef)).body
    pairs = [(getattr(cp, name), node) for name, node in functions.items()]
    pairs += [(getattr(cp.Figure, n.name), n) for n in methods if isinstance(n, ast.FunctionDef)]
    for member, node in pairs:
        declared = [a.arg for a in node.args.args + node.args.kwonlyargs]
        assert list(inspect.signature(member).parameters) == declared, node.name
