"""Every chart type and the features around them."""

import datetime as dt
import importlib.util
import struct
import sys
import zlib
from pathlib import Path

import numpy as np
import pytest

cp = pytest.importorskip("carbonplot")

ROOT = Path(__file__).parents[1]
spec = importlib.util.spec_from_file_location("carbonplot_gallery", ROOT / "examples/gallery.py")
gallery = importlib.util.module_from_spec(spec)
spec.loader.exec_module(gallery)


def pixels(png):
    """Rows of RGBA or RGB bytes of a PNG with 8 bits per channel."""
    assert png[:8] == b"\x89PNG\r\n\x1a\n"
    at, data = 8, b""
    while at < len(png):
        length, kind = struct.unpack(">I4s", png[at : at + 8])
        body = png[at + 8 : at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color = struct.unpack(">IIBB", body[:10])
            assert depth == 8
        elif kind == b"IDAT":
            data += body
        at += length + 12
    channels = {2: 3, 6: 4}[color]
    raw = np.frombuffer(zlib.decompress(data), np.uint8).reshape(height, 1 + width * channels)
    rows = np.zeros((height + 1, width * channels), np.uint8)
    for i, row in enumerate(raw):
        kind, line, above = row[0], row[1:].copy(), rows[i]
        if kind == 2:
            line += above
        elif kind:
            for k in range(len(line)):
                left = int(line[k - channels]) if k >= channels else 0
                corner = int(above[k - channels]) if k >= channels else 0
                up = int(above[k])
                guess = left + up - corner
                near = min((abs(guess - v), n, v) for n, v in enumerate((left, up, corner)))[2]
                line[k] = (int(line[k]) + {1: left, 3: (left + up) // 2, 4: near}[kind]) & 255
        rows[i + 1] = line
    return rows[1:].reshape(height, width, channels)


@pytest.mark.parametrize("name", gallery.EXAMPLES)
def test_every_example_draws(name):
    figure = gallery.EXAMPLES[name][1]()
    svg = figure.to_svg()
    assert svg.startswith("<svg") and "NaN" not in svg and "inf" not in svg.split("<path", 1)[-1][:2000]
    assert figure.to_pdf().startswith(b"%PDF")
    # Equal input makes equal output.
    assert gallery.EXAMPLES[name][1]().to_svg() == svg


def test_every_method_has_an_example():
    source = (ROOT / "examples/gallery.py").read_text("utf-8")
    helpers = {"add", "extend", "axis", "interactive", "save", "show", "to_html", "to_pdf", "to_png", "to_svg"}
    methods = {n for n in dir(cp.Figure) if n[0] != "_"} - helpers
    assert [n for n in sorted(methods) if f".{n}(" not in source] == ["hspan", "vline"]


def test_marks_land_on_their_values():
    fig = cp.Figure(axes=False, grid=False, zero_line=False, size=(400, 400), xlim=(0, 4), ylim=(0, 4))
    image = pixels(fig.bar([2], [2], color="#ff0000", bar_width=1.0).to_png())[..., :3].astype(int)
    red = np.argwhere((image[..., 0] > 250) & (image[..., 1] < 5))
    (top, left), (bottom, right) = red.min(0), red.max(0)
    # One unit wide and two high, in the middle of X and from the lower edge.
    width, height = (right - left + 1), (bottom - top + 1) / 2
    assert 80 < width < 101 and 80 < height < 101
    assert abs((left + right) / 2 - 200) < 15


def test_names_and_dates_on_x():
    days = [dt.date(2026, 1, d) for d in (1, 2, 3)]
    stamps = np.array(days, dtype="datetime64[s]")
    assert cp.Figure().line(days, [1, 2, 3]).to_svg() == cp.Figure().line(stamps, [1, 2, 3]).to_svg()
    aware = [dt.datetime(2026, 1, d, 3, tzinfo=dt.timezone(dt.timedelta(hours=3))) for d in (1, 2, 3)]
    assert cp.Figure().line(aware, [1, 2, 3]).to_svg() == cp.Figure().line(stamps, [1, 2, 3]).to_svg()
    fig = cp.Figure().line(days, [1, 2, 3]).vline(days[1])
    assert fig._chart["x"]["time"] and fig._layers[1]["at"] == fig._layers[0]["x"][1]
    # A second layer may bring its own names in any order.
    fig = cp.Figure().bar(["a", "b"], [1, 2]).scatter(["b", "c"], [3, 4])
    assert fig._chart["x"]["categories"] == ["a", "b", "c"]
    assert fig._layers[1]["x"].tolist() == [1, 2]
    fig.text("c", 4, "peak")
    with pytest.raises(ValueError, match="no category"):
        fig.text("d", 4, "peak")


def test_columns_by_name():
    table = {"t": [0, 1, 2, 3], "u": np.float32([1, 3, 2, 4]), "g": ["a", "b", "a", "b"]}
    fig = cp.Figure().line("t", "u", data=table)
    assert fig._chart["x_label"] == "t" and fig._layers[0]["name"] == "u"
    split = cp.Figure().box("u", by="g", data=table)
    assert split.to_svg() == cp.Figure().box({"a": [1, 2], "b": [3, 4]}).to_svg()
    with pytest.raises(ValueError, match="no column"):
        fig.line("t", "missing", data=table)
    with pytest.raises(ValueError, match="needs data="):
        fig.line("t", "u")
    pd = pytest.importorskip("pandas")
    assert cp.Figure().line("t", "u", data=pd.DataFrame(table)).to_svg() == fig.to_svg()


def test_mistakes_leave_the_figure_unchanged():
    fig = cp.Figure().line([0, 1], [0, 1])
    before = fig.to_svg()
    for message, call in [
        ("equally|same|length", lambda: fig.line([0, 1], [0, 1, 2])),
        ("does not accept", lambda: fig.line([0, 1], [0, 1], colour="#ffffff")),
        ("one-dimensional", lambda: fig.scatter(np.eye(2), [0, 1])),
        ("numbers", lambda: fig.line([0, 1], ["a", object()])),
        ("real", lambda: fig.line([0, 1], [1j, 2])),
        ("model", lambda: fig.fit([0, 1, 2], [0, 1, 2], "magic")),
        ("axis x, y or y2", lambda: fig.axis("z")),
        ("Unknown legend", lambda: cp.Figure(legend="top")),
        ("theme", lambda: cp.Figure(theme="neon")),
        ("another figure", lambda: fig.inset(fig, 0, 0, 0.5, 0.5)),
        ("parent", lambda: cp.Figure().sunburst(["a"], ["b"], [1])),
        ("no column", lambda: fig.extend(z=[1])),
    ]:
        with pytest.raises(ValueError, match=message):
            call()
    assert fig.to_svg() == before


def test_extend_is_a_moving_window():
    fig = cp.Figure().line([0, 1, 2], [0, 1, 0]).extend(x=3, y=1)
    assert fig.to_svg() == cp.Figure().line([0, 1, 2, 3], [0, 1, 0, 1]).to_svg()
    fig.extend(x=[4, 5], y=[0, 1], limit=3)
    assert fig._layers[0]["x"].tolist() == [3, 4, 5]


def test_later_changes_to_the_input_do_not_matter():
    y = np.array([0.0, 1.0, 2.0])
    fig = cp.Figure().line([0, 1, 2], y)
    before = fig.to_svg()
    y[:] = 9
    assert fig.to_svg() == before


def test_fit_returns_its_parameters():
    x = np.linspace(0, 5, 20)
    result = cp.fit(x, 3 * x - 2)
    assert result.r2 == pytest.approx(1) and result.rmse == pytest.approx(0, abs=1e-9)
    assert sorted(result.params.values()) == pytest.approx([-2, 3])
    assert result.y == pytest.approx(3 * result.x - 2)
    with pytest.raises(ValueError):
        cp.fit([1], [2])


def test_themes_and_pages():
    images = {theme: cp.Figure(theme=theme).line([0, 1], [0, 1]).to_png() for theme in cp.THEMES}
    assert len(set(images.values())) == len(cp.THEMES)
    figures = [cp.Figure().line([0, 1], [0, 1]) for _ in range(3)]
    page = cp.grid(figures, cells=[(0, 0, 2, 1), (0, 1), (1, 1)], heights=[2, 1], size=(800, 600))
    assert pixels(page.to_png())[..., 0].shape == (600, 800)
    with pytest.raises(ValueError):
        cp.grid(figures, cells=[(0, 0)])


def test_html_is_self_contained(tmp_path):
    fig = cp.Figure("</script><b>").line([0, 1], [0, 1])
    try:
        fig.save(tmp_path / "chart.html")
    except RuntimeError as error:
        pytest.skip(str(error))
    text = (tmp_path / "chart.html").read_text("utf-8")
    assert "<b>" not in text and "http" not in text.split("<script")[1].split("*/", 1)[1]
    assert text.count("</script>") == 1


if __name__ == "__main__":
    sys.exit(pytest.main([__file__]))
