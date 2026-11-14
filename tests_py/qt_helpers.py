"""Qt byte fixtures only: no QApplication, windows, raster or host imports.

Glyph primitives ported from Datenburg/plot/plot_carbon_canvas.py:2024-2061;
source path/ranges/hashes are recorded in docs/PROVENANCE.md.
SHA-256: 243678c25fe73fbe22354c0a3f6261d34e123afd3bfde42fe2178a4797a7dc9e
"""
from PyQt6.QtCore import QBuffer, QIODevice, QPointF, QRectF
from PyQt6.QtGui import QColor, QPainter, QPen, QPicture, QPolygonF


def glyph(shape, opacity=55, format_version=23):
    # Datenburg's codec accepts QPIC 23; Qt 6.12 defaults to QPIC 24.
    # Explicit legacy recording exercises the unchanged supported format.
    picture = QPicture(format_version)
    painter = QPainter(picture)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
    color = QColor('#2563EB')
    color.setAlphaF(opacity / 100.)
    painter.setPen(QPen(QColor('white'), 1.3))
    painter.setBrush(color)
    if shape == 'circle':
        painter.drawEllipse(QPointF(0., 0.), 2.5, 2.5)
    elif shape == 'square':
        r = 2.5 * .88
        painter.drawRect(QRectF(-r, -r, 2*r, 2*r))
    else:
        r = 2.5 * 1.12
        vertices = [(0., -r), (r, 0.), (0., r), (-r, 0.)] if shape == 'diamond' else [(0., -r), (r*.95, r*.78), (-r*.95, r*.78)]
        painter.drawPolygon(QPolygonF([QPointF(x,y) for x,y in vertices]))
    painter.end()
    buffer = QBuffer()
    buffer.open(QIODevice.OpenModeFlag.WriteOnly)
    assert picture.save(buffer)
    return bytes(buffer.data())
