"""Native portions of Datenburg transport/dense/render parity tests.

Source files, line ranges and SHA-256: docs/PROVENANCE.md (Stage 4b).
Pixel/render/widget/export oracles stay in Datenburg.

Sources under D:/MySoftware/Datenburg/tests/:
test_carbon_plot_native_transport.py:184-211,282-287,321-326
SHA-256: ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522
test_carbon_plot_dense_markers.py:46-89
SHA-256: 72699941714c8c6b52b58f01f37b31a9b68fa0ec7e6ff4b8e539494fb654d659
test_carbon_plot_render_parity.py:15-29,49-53,129-139,234-256
SHA-256: 50cd51d54081d9235f4e597f6cb993260d09eb5babf227547930ce4c3fdedef3
"""
import json
import struct

import numpy as np
import pytest
from carbonplot_native import CarbonPlotLayout
from PyQt6.QtCore import QByteArray, QDataStream, QPointF
from PyQt6.QtGui import QPainterPath, QPicture

from test_transport import request, plain
from qt_helpers import glyph


def decode(data):
    path = QPainterPath()
    stream = QDataStream(QByteArray(data))
    stream >> path
    assert stream.status() == QDataStream.Status.Ok
    return path


def test_native_path_and_point_picking_keep_gaps_order_and_last_tie():
    payload = request(0, np.array([0.,1.,1.,np.nan,3.,4.,4.]), np.array([0.,1.,1.,2.,3.,4.,4.]))
    layout = CarbonPlotLayout()
    layout.main_plot_render_snapshot(payload)
    path = decode(layout.main_plot_path(0,[0.,5.,0.,5.],[10.,20.,400.,300.]))
    expected = QPainterPath()
    connected = False
    for x,y in zip(payload['entries'][0]['x'],payload['entries'][0]['y']):
        if not np.isfinite(x) or not np.isfinite(y):
            connected = False
            continue
        (expected.lineTo if connected else expected.moveTo)(QPointF(10.+x/5.*400.,320.-y/5.*300.))
        connected = True
    assert path == expected
    assert layout.main_plot_pick([0.,5.,0.,5.],[10.,20.,400.,300.],[330.,80.],10.)[1] == 6
    assert layout.main_plot_pick([0.,5.,0.,5.],[10.,20.,400.,300.],[700.,800.],10.) is None


def test_nonmonotonic_path_and_unknown_picture_preserve_source():
    layout = CarbonPlotLayout()
    payload = request(0,np.array([0.,10.,8.,6.,4.,12.]),np.array([0.,1.,3.,-4.,2.,1.]))
    before = layout.main_plot_render_snapshot(payload)
    args = (0,[3.,7.,-1.,2.],[10.,10.,960.,600.])
    assert layout.main_plot_path(*args,10.) == layout.main_plot_path(*args)
    assert layout.main_plot_marker_picture(*args,10.,b'unknown') is None
    assert list(before['result']['analysis']['series'][0]['points']) == list(layout.main_plot_render_snapshot(payload)['result']['analysis']['series'][0]['points'])


@pytest.mark.parametrize('mode',[0,1,2,8])
@pytest.mark.parametrize('shape',['circle','square','diamond','triangle'])
@pytest.mark.parametrize('opacity',[55,100])
def test_full_resolution_native_geometry_and_picture(mode,shape,opacity):
    x = np.linspace(0.,10.,150)
    y = np.sin(x); y[55] = np.nan
    payload = request(mode,x,y)
    payload['entries'][0]['style']['marker'].update(shape=shape,count=25)
    payload['entries'][0]['style']['opacity'] = opacity
    native = CarbonPlotLayout()
    actual = native.main_plot_render_snapshot(payload)['result']
    expected = json.loads(CarbonPlotLayout().main_plot_snapshot_json(json.dumps(plain(payload))))['result']
    assert len(actual['analysis']['series'][0]['points']) == len(expected['analysis']['series'][0]['points'])
    d,r = [0.,10.,-1.,1.],[0.,0.,500.,300.]
    _, centers = native.main_plot_markers(0,d,r)
    for px,py in centers:
        hit = native.main_plot_pick(d,r,[px,py],.001)
        assert hit is not None
        assert hit[2] == x[hit[1]] and hit[3] == y[hit[1]]
    data = native.main_plot_marker_picture(0,d,r,10.,glyph(shape,opacity))
    assert isinstance(data,bytes)
    picture = QPicture(); picture.setData(data)
    assert not picture.isNull()
    assert data[:4] == b'QPIC' and data[-2:] == b'\x1f\x00'


@pytest.mark.parametrize('dpr',[1.,1.25,1.5,2.])
@pytest.mark.parametrize('width',[1.,1.75,2.,4.])
def test_dense_tiles_decode_all_vertices_and_gaps(dpr,width):
    x=np.linspace(0.,100.,20000); y=2.+np.sin(x/3.); y[5000:5100]=np.nan
    payload=request(0,x,y); payload['entries'][0]['style'].update(width=width,opacity=55)
    native=CarbonPlotLayout(); native.main_plot_render_snapshot(payload)
    d,r=[0.,100.,0.,4.],[0.,0.,960.,600.]
    tiles=native.main_plot_tiles(0,d,r,dpr,width+2.)
    assert tiles
    for left,right,data in tiles:
        pixel = round(left*dpr)
        assert left == pixel/dpr and right == (pixel+64)/dpr
        path=decode(data)
        assert path.elementCount()>0
        for i in range(path.elementCount()):
            p=path.elementAt(i)
            index=round(p.x/960.*100./100.*19999)
            assert np.isfinite(y[index])
            assert p.x == x[index]/100.*960.
            assert p.y == 600.-y[index]/4.*600.


@pytest.mark.parametrize('count',[5000,99999,100000,120000,1000000])
def test_dense_stamp_native_threshold_and_full_source(count):
    rng=np.random.default_rng(3)
    x,y=rng.uniform(0.,1.,count),rng.uniform(0.,1.,count)
    native=CarbonPlotLayout(); native.main_plot_render_snapshot(request(1,x,y))
    # An opaque one-pixel premultiplied sprite requires no Qt raster oracle.
    args=(0,[0.,1.,0.,1.],[0.,0.,64.,40.],14.,struct.pack('<I',0xff2563eb),(1,1),(0.,0.),(65,41),1.)
    data=native.main_plot_marker_stamp(*args)
    if count<100000:
        assert data is None
    else:
        assert isinstance(data,bytes) and len(data)==65*41*4
        assert any(data)
    assert native.main_plot_markers(0,[0.,1.,0.,1.],[0.,0.,64.,40.])[1].shape == (count,2)


@pytest.mark.parametrize('shape',['circle','square','diamond','triangle'])
@pytest.mark.parametrize('opacity',[55,100])
def test_fractional_marker_batch_native_recipe(shape,opacity):
    rng=np.random.default_rng(92)
    x,y=rng.random(1024),rng.random(1024)
    x[:128]=np.nextafter(np.arange(128)/128.,1.)
    payload=request(1,x,y); payload['entries'][0]['style']['marker']['shape']=shape
    native=CarbonPlotLayout(); native.main_plot_render_snapshot(payload)
    d,r=[0.,1.,0.,1.],[0.,0.,500.,300.]
    _,centers=native.main_plot_markers(0,d,r)
    assert np.array_equal(centers[:,0],x*500.)
    assert np.array_equal(centers[:,1],300.-y*300.)
    data=native.main_plot_marker_picture(0,d,r,10.,glyph(shape,opacity))
    assert isinstance(data,bytes)
    assert native.main_plot_marker_picture(0,d,r,10.,glyph(shape,opacity,24)) is None
