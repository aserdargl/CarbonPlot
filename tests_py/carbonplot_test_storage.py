"""Paths shared by the CarbonPlot Python test loader and comparison reports."""

import os
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
WINDOWS_TEST_OUTPUT = Path("D:/Temp_Test/CarbonPlot_test/temp_test/test_x/carbonplot_x")
NATIVE_DIR = Path(os.environ.get(
    "CARBONPLOT_PY_DIR",
    WINDOWS_TEST_OUTPUT / "python_native_x" if os.name == "nt" else ROOT / "target/python",
))
COMPARISON_DIR = WINDOWS_TEST_OUTPUT / "python_comparison_x" if os.name == "nt" else ROOT / "target"


def comparison_report(name: str) -> Path:
    COMPARISON_DIR.mkdir(parents=True, exist_ok=True)
    return COMPARISON_DIR / name
