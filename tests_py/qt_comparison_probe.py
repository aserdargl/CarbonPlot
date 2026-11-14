"""Isolated, read-only extension comparison. Stdout is a pickle of exact bytes."""
import importlib.util
import inspect
from pathlib import Path
import pickle
import random
import sys

import numpy as np

sys.path.insert(0,str(Path(__file__).resolve().parent))
from qt_helpers import glyph
import json

path,name=sys.argv[1:3]
spec=importlib.util.spec_from_file_location(name,path)
native=importlib.util.module_from_spec(spec); spec.loader.exec_module(native)
records=[]

def normalize(value):
    if isinstance(value,float): return ('f64',value.hex())
    if isinstance(value,np.ndarray): return ('array',str(value.dtype),value.shape,value.tobytes())
    if isinstance(value,(tuple,list)): return (type(value).__name__,[normalize(v) for v in value])
    return value  # bytes stay complete bytes, never a digest or tolerance

def call(label,fn,*args):
    try: records.append((label,'ok',normalize(fn(*args))))
    except Exception as error: records.append((label,'error',type(error).__name__,str(error)))

def request(mode,x,y,shape='circle'):
    entry=dict(id='source',name='Source',x=x,y=y,style=dict(color='#2563EB',width=2.,style=1,marker=dict(shape=shape,count=25,size=7)))
    if mode==7: entry.update(x_err=np.full(len(x),.1),y_err=np.full(len(x),.2))
    if mode==12: entry['z']=np.arange(len(x),dtype=float)
    return dict(config=dict(plot_type=mode,grid_visible=True,zero_origin=True),entries=[entry],axis_powers=dict(x=0,y=0),axis_limits=dict(x=None,y=None),title='Test',empty_message='Empty',language='en')

for method in ['main_plot_path','main_plot_tiles','main_plot_marker_picture','main_plot_markers','main_plot_marker_stamp']:
    records.append(('signature',method,str(inspect.signature(getattr(native.CarbonPlotLayout,method)))))
d,r=[0.,10.,-2.,2.],[13.25,20.,760.,500.]
empty=native.CarbonPlotLayout()
call('no scene path',empty.main_plot_path,0,d,r)
call('no path tiles',empty.main_plot_tiles,0,d,r,1.,10.)
call('no scene picture',empty.main_plot_marker_picture,0,d,r,10.,b'unknown')
rng=random.Random(474)
for turn in range(32):
    x=np.linspace(-10.,20.,65)
    if turn%2: x[10:20]=x[10:20][::-1]
    y=np.array([rng.uniform(-3.,3.) for _ in x]); y[30]=np.nan
    shape=['circle','square','diamond','triangle'][turn%4]
    model=native.CarbonPlotLayout()
    payload=request(turn%13,x,y,shape)
    model.main_plot_render_snapshot(payload)
    for index in [0,1,999]:
        for margin in [None,0.,10.,-1.,float('nan'),float('inf')]:
            call('native path',model.main_plot_path,index,d,r,margin)
    for margin in [10.,-1.,float('nan'),float('inf')]:
        for template in [glyph(shape),b'unknown',glyph('circle'),glyph(shape,format_version=24)]:
            call('picture',model.main_plot_marker_picture,0,d,r,margin,template)
    call('markers',model.main_plot_markers,0,d,r)
    # Legacy JSON branch uses complete paths and ignores clip_margin.
    plain=json.loads(json.dumps(payload,default=lambda a:[float(v) if np.isfinite(v) else None for v in a]))
    model.main_plot_snapshot_json(json.dumps(plain))
    for margin in [None,10.,-1.]: call('legacy path',model.main_plot_path,0,d,r,margin)
for dpr in [1.,1.25,1.5,2.]:
    x=np.linspace(0.,100.,20000); y=2.+np.sin(x/3.); y[5000:5100]=np.nan
    model=native.CarbonPlotLayout(); model.main_plot_render_snapshot(request(0,x,y))
    for margin in [0.,2.,10.,-1.,float('nan')]:
        call('dense tiles',model.main_plot_tiles,0,[0.,100.,0.,4.],[0.,0.,960.,600.],dpr,margin)
    call('dense path',model.main_plot_path,0,[0.,100.,0.,4.],[0.,0.,960.,600.],10.)
for count in [5000,99999,100000,120000]:
    gen=np.random.default_rng(3)
    x,y=gen.uniform(0.,1.,count),gen.uniform(0.,1.,count)
    model=native.CarbonPlotLayout(); model.main_plot_render_snapshot(request(1,x,y))
    for size in [(1,1),(0,1)]:
        call('stamp',model.main_plot_marker_stamp,0,[0.,1.,0.,1.],[0.,0.,64.,40.],14.,b'\xeb\x63\x25\xff',size,(0.,0.),(65,41),1.)
    call('dense markers',model.main_plot_markers,0,[0.,1.,0.,1.],[0.,0.,64.,40.])
for shape in ['circle','square','diamond','triangle']:
    for opacity in [55,100]:
        gen=np.random.default_rng(92)
        x,y=gen.random(1024),gen.random(1024)
        x[:128]=np.nextafter(np.arange(128)/128.,1.)
        model=native.CarbonPlotLayout(); model.main_plot_render_snapshot(request(1,x,y,shape))
        call('fractional centers',model.main_plot_markers,0,[0.,1.,0.,1.],[0.,0.,500.,300.])
        call('fractional QPIC',model.main_plot_marker_picture,0,[0.,1.,0.,1.],[0.,0.,500.,300.],10.,glyph(shape,opacity))
pickle.dump(records,sys.stdout.buffer,protocol=5)
