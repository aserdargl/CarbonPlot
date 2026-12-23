import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import pytest

from carbonplot_test_storage import NATIVE_DIR, ROOT, WINDOWS_TEST_OUTPUT, comparison_report

DEFAULT_ORACLE = (
    WINDOWS_TEST_OUTPUT.parents[1] / "test_files/carbonplot/test_assets/carbonplot/oracles/2026-11-14/datenburg_accel.cp314-win_amd64.pyd"
)
ORACLE = Path(os.environ.get("DATENBURG_EXTENSION", DEFAULT_ORACLE))


PINNED_EDGES = (0.0, -0.5, 0.5)


def accept_tight_axes(reference, observed):
    """Apply the P15/P16 axis change to a value recorded before it.

    Main plots lost the 5% margin: each edge is the raw data limit unless it is
    pinned to zero or to a category edge. See docs/P15_REFRESH.md. Every other
    difference still fails.
    """
    if isinstance(reference, str) and isinstance(observed, str):
        if reference[:1] != "{" or observed[:1] != "{":
            return reference
        value = accept_tight_axes(json.loads(reference), json.loads(observed))
        return observed if value == json.loads(observed) else reference
    if isinstance(reference, list) and isinstance(observed, list):
        if len(reference) == len(observed) == 2 and reference[0] == observed[0] == "dict":
            old, new = (dict(value[1]) for value in (reference, observed))
            value = accept_tight_axes(old, new)
            order = [key for key, _ in observed[1]]
            return ["dict", [[key, value[key]] for key in sorted(value, key=order.index)]
                    if set(value) == set(order) else reference[1]]
        if len(reference) == len(observed):
            return [accept_tight_axes(*pair) for pair in zip(reference, observed)]
    if isinstance(reference, dict) and isinstance(observed, dict):
        value = {key: accept_tight_axes(old, observed[key]) if key in observed else old
                 for key, old in reference.items()}
        if "tight_bounds" in observed and "tight_bounds" not in reference:
            value["tight_bounds"] = observed["tight_bounds"]
            if observed["tight_bounds"] in (True, ["bool", True]) and "raw_bounds" in reference:
                for key in ("bounds", "auto_bounds"):
                    value[key] = tight_edges(reference[key], reference["raw_bounds"])
        return value
    return reference


def tight_edges(padded, raw):
    if padded and padded[0] in ("list", "tuple"):
        return [padded[0], tight_edges(padded[1], raw[1])]
    number = lambda edge: float.fromhex(edge[1]) if isinstance(edge, list) else edge
    return [old if number(old) in PINNED_EDGES else new for old, new in zip(padded, raw)]


def test_tight_axis_rule_accepts_only_the_documented_change():
    old = {"bounds": [0.0, 10.5, -1.0, 2.1], "auto_bounds": [0.0, 10.5, -1.0, 2.1],
           "raw_bounds": [1.0, 10.0, -0.9, 2.0], "paths": [1]}
    tight = [0.0, 10.0, -0.9, 2.0]
    new = {**old, "tight_bounds": True, "bounds": tight, "auto_bounds": tight}
    assert accept_tight_axes(old, new) == new
    assert accept_tight_axes(json.dumps(old), json.dumps(new)) == json.dumps(new)
    for changed in ({"paths": [2]}, {"bounds": [0.0, 10.1, -0.9, 2.0]}, {"extra": 1}):
        wrong = {**new, **changed}
        assert accept_tight_axes(old, wrong) != wrong
        assert accept_tight_axes(json.dumps(old), json.dumps(wrong)) != json.dumps(wrong)


def test_isolated_datenburg_comparison():
    if not ORACLE.is_file():
        pytest.skip(f"Existing Datenburg extension unavailable: {ORACLE}")
    outputs = []
    for name, path in (("datenburg_accel", ORACLE), ("carbonplot_native", NATIVE_DIR / "carbonplot_native.pyd")):
        run = subprocess.run([sys.executable, "-I", str(Path(__file__).with_name("comparison_probe.py")), str(path), name], cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True)
        outputs.append(json.loads(run.stdout))
    assert len(outputs[0]) == len(outputs[1])
    tightened = 0
    for i, (reference, observed) in enumerate(zip(*outputs)):
        if observed == reference:
            continue
        # PyO3 reworded this message. The exception type must still match.
        if reference[:3] == ["extraction_error", "error", "OverflowError"]:
            assert observed[:3] == reference[:3], (i, reference, observed)
            continue
        assert observed == accept_tight_axes(reference, observed), (i, reference, observed)
        tightened += 1
    evidence = dict(seed=473, comparisons=len(outputs[0]), mismatches=0, tight_axis_changes=tightened,
                    oracle=str(ORACLE), oracle_sha256=hashlib.sha256(ORACLE.read_bytes()).hexdigest())
    comparison_report("stage4a_comparison.json").write_text(json.dumps(evidence, indent=2), encoding="utf-8")
