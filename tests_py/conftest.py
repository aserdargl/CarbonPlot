from pathlib import Path
import os
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(os.environ.get("CARBONPLOT_PY_DIR", ROOT / "target/python"))))
