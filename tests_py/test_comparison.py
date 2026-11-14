import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import pytest

ROOT = Path(__file__).resolve().parents[1]
ORACLE = Path(os.environ.get("DATENBURG_EXTENSION", "D:/MySoftware/Datenburg/.venv/Lib/site-packages/datenburg_accel/datenburg_accel.cp314-win_amd64.pyd"))


def test_isolated_datenburg_comparison():
    if not ORACLE.is_file():
        pytest.skip(f"Existing Datenburg extension unavailable: {ORACLE}")
    outputs = []
    for name, path in (("datenburg_accel", ORACLE), ("carbonplot_native", ROOT / "target/python/carbonplot_native.pyd")):
        run = subprocess.run([sys.executable, "-I", str(Path(__file__).with_name("comparison_probe.py")), str(path), name], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True)
        outputs.append(json.loads(run.stdout))
    assert len(outputs[0]) == len(outputs[1])
    for i, (reference, observed) in enumerate(zip(*outputs)):
        assert observed == reference, (i, reference, observed)
    evidence = dict(seed=473, comparisons=len(outputs[0]), mismatches=0,
                    oracle=str(ORACLE), oracle_sha256=hashlib.sha256(ORACLE.read_bytes()).hexdigest())
    (ROOT / "target/stage4a_comparison.json").write_text(json.dumps(evidence, indent=2), encoding="utf-8")
