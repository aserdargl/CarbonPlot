import os
import sys
import tempfile
from pathlib import Path

import pytest

from carbonplot_test_storage import NATIVE_DIR, WINDOWS_TEST_OUTPUT

sys.path.insert(0, str(NATIVE_DIR))


@pytest.hookimpl(tryfirst=True)
def pytest_configure(config):
    if os.name == "nt":
        default = WINDOWS_TEST_OUTPUT / "pytest_temp_x"
        if not os.environ.get("PYTEST_DEBUG_TEMPROOT"):
            os.environ["PYTEST_DEBUG_TEMPROOT"] = str(default)
        pytest_temp = Path(os.environ["PYTEST_DEBUG_TEMPROOT"])
        pytest_temp.mkdir(parents=True, exist_ok=True)
        process_temp = pytest_temp / "python_temp_x" if pytest_temp == default else pytest_temp
        process_temp.mkdir(exist_ok=True)
        original_tempdir = tempfile.tempdir
        config.add_cleanup(lambda: setattr(tempfile, "tempdir", original_tempdir))
        tempfile.tempdir = str(process_temp)
        if config.pluginmanager.hasplugin("cacheprovider"):
            config.inicfg.setdefault("cache_dir", str(WINDOWS_TEST_OUTPUT / "pytest_cache_x"))
