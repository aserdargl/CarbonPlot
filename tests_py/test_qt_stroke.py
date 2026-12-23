"""Call the Qt stroke bridge with the entry points of the installed Qt."""

import ctypes
import platform
import sys
from pathlib import Path

import carbonplot_native as native
import numpy as np
import pytest

if sys.platform != "win32" or platform.machine().lower() not in {"amd64", "x86_64"}:
    pytest.skip("The bridge targets the Windows x64 Qt ABI", allow_module_level=True)

QtCore = pytest.importorskip("PyQt6.QtCore")
QtGui = pytest.importorskip("PyQt6.QtGui")
sip = pytest.importorskip("PyQt6.sip")

if QtCore.qVersion().rsplit(".", 1)[0] != native._CARBON_PLOT_QT_STROKE_ABI:
    pytest.skip("The installed Qt has a different ABI", allow_module_level=True)

SIZE = [80, 40]
SYMBOLS = (
    "?createStroke@QPainterPathStroker@@QEBA?AVQPainterPath@@AEBV2@@Z",
    "?elementCount@QPainterPath@@QEBAHXZ",
    "?elementAt@QPainterPath@@QEBA?AVElement@1@H@Z",
    "??1QPainterPath@@QEAA@XZ",
)


@pytest.fixture(scope="module")
def addresses():
    binaries = QtCore.QLibraryInfo.path(QtCore.QLibraryInfo.LibraryPath.BinariesPath)
    library = ctypes.CDLL(str(Path(binaries) / "Qt6Gui.dll"))
    return [ctypes.cast(getattr(library, name), ctypes.c_void_p).value for name in SYMBOLS]


@pytest.fixture
def stroke():
    path = QtGui.QPainterPath(QtCore.QPointF(10, 10))
    path.lineTo(60, 10)
    path.lineTo(60, 30)
    stroker = QtGui.QPainterPathStroker()
    stroker.setWidth(4)
    return stroker, path


def draw(addresses, stroker, path, scale=1.0, offset=0.0, color=0xFF336699):
    pixels = np.zeros(SIZE[0] * SIZE[1] * 4, dtype=np.uint8)
    drawn = native._carbon_plot_raster_qt_stroke(
        pixels, SIZE, [0, 0, *SIZE], addresses, stroker, path, scale, offset, color
    )
    return drawn, pixels.reshape(SIZE[1], SIZE[0], 4)


def test_real_qt_outline_matches_the_serialized_outline(addresses, stroke):
    stroker, path = stroke
    # Repetition would expose a leaked or doubly destroyed Qt path.
    for _ in range(200):
        drawn, image = draw(addresses, sip.unwrapinstance(stroker), sip.unwrapinstance(path))
        assert drawn
    assert image[10, 30].tolist() == [0x99, 0x66, 0x33, 0xFF]
    assert image[20, 60].tolist() == [0x99, 0x66, 0x33, 0xFF]
    assert not image[25, 30].any()

    data = QtCore.QByteArray()
    stream = QtCore.QDataStream(data, QtCore.QIODevice.OpenModeFlag.WriteOnly)
    stream << stroker.createStroke(path)
    expected = np.zeros(image.size, dtype=np.uint8)
    assert native._carbon_plot_raster_outline(
        expected, SIZE, [0, 0, *SIZE], data.data(), 1.0, 0.0, 0xFF336699
    )
    assert np.array_equal(image.ravel(), expected)
    assert path.elementCount() == 3


def test_invalid_arguments_are_refused_before_calling_qt(addresses, stroke):
    stroker, path = (sip.unwrapinstance(value) for value in stroke)
    for index in range(4):
        missing = [*addresses]
        missing[index] = 0
        assert not draw(missing, stroker, path)[0]
    for arguments in [(0, path), (stroker, 0), (stroker + 1, path), (stroker, path + 1)]:
        assert not draw(addresses, *arguments)[0]
    for options in [{"scale": float("nan")}, {"offset": float("inf")}, {"color": 0x10FFFFFF}]:
        drawn, image = draw(addresses, stroker, path, **options)
        assert not drawn and not image.any()
