import hashlib
import json
import pickle
from pathlib import Path
import subprocess
import sys

from carbonplot_test_storage import NATIVE_DIR, ROOT, comparison_report
from test_comparison import ORACLE


def test_qt_exact_bytes_against_existing_datenburg_extension():
    assert ORACLE.is_file(), f'Required byte oracle unavailable: {ORACLE}'
    outputs=[]
    for name,path in [('datenburg_accel',ORACLE),('carbonplot_native',NATIVE_DIR/'carbonplot_native.pyd')]:
        run=subprocess.run([sys.executable,'-I',str(Path(__file__).with_name('qt_comparison_probe.py')),str(path),name],cwd=ROOT,capture_output=True,check=True)
        outputs.append(pickle.loads(run.stdout))
    assert len(outputs[0])==len(outputs[1])
    for index,(expected,actual) in enumerate(zip(*outputs)):
        assert expected==actual, (index,expected[:2],actual[:2])
    def byte_count(v):
        if isinstance(v,bytes): return 1
        if isinstance(v,(list,tuple)): return sum(map(byte_count,v))
        return 0
    by_label={}
    for entry in outputs[0]:
        by_label[entry[0]]=by_label.get(entry[0],0)+byte_count(entry)
    assert by_label['picture']>0 and by_label['dense tiles']>0 and by_label['stamp']>0
    evidence=dict(seed=474,comparisons=len(outputs[0]),exact_byte_buffers=byte_count(outputs[0]),byte_buffers_by_label=by_label,mismatches=0,oracle=str(ORACLE),oracle_sha256=hashlib.sha256(ORACLE.read_bytes()).hexdigest())
    comparison_report('stage4b_comparison.json').write_text(json.dumps(evidence,indent=2),encoding='utf-8')
