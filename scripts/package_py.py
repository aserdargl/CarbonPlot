"""Build a versioned, checksum-pinned ABI3 wheel for downstream applications.

Uses build_py.ps1; does not install packages or launch the application.
"""
from __future__ import annotations

import argparse
import base64
import csv
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def package(output: Path) -> Path:
    if sys.platform != "win32" or platform.machine().lower() not in {"amd64", "x86_64"} or sys.maxsize <= 2**32:
        raise RuntimeError("Build this release with Windows AMD64 Python")
    environment = dict(os.environ)
    for key in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"):
        environment.pop(key, None)
    environment["RUSTFLAGS"] = "-C target-cpu=x86-64"
    subprocess.run([
        "powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File",
        str(ROOT / "scripts/build_py.ps1"), "-Python", sys.executable,
    ], cwd=ROOT, check=True, env=environment)
    version = tomllib.loads((ROOT / "crates/carbonplot-py/Cargo.toml").read_text())["package"]["version"]
    binary = (ROOT / "target/python/carbonplot_native.pyd").read_bytes()
    # Limited API must link python3.dll, never the interpreter-specific DLL.
    if b"python3.dll\0" not in binary.lower() or b"python314.dll\0" in binary.lower():
        raise RuntimeError("Extension does not link the Windows stable Python ABI")
    output.mkdir(parents=True, exist_ok=True)
    wheel = output / f"carbonplot_native-{version}-cp310-abi3-win_amd64.whl"
    info = f"carbonplot_native-{version}.dist-info"
    members = {
        "carbonplot_native.pyd": binary,
        f"{info}/METADATA": (
            f"Metadata-Version: 2.1\nName: carbonplot-native\nVersion: {version}\n"
            "Requires-Python: >=3.10\nRequires-Dist: numpy\n\nStandalone CarbonPlot engine.\n"
        ).encode(),
        f"{info}/WHEEL": b"Wheel-Version: 1.0\nGenerator: carbonplot-package\nRoot-Is-Purelib: false\nTag: cp310-abi3-win_amd64\n",
    }
    records = io.StringIO(newline="")
    writer = csv.writer(records, lineterminator="\n")
    for name, content in members.items():
        digest = base64.urlsafe_b64encode(hashlib.sha256(content).digest()).rstrip(b"=").decode()
        writer.writerow([name, f"sha256={digest}", len(content)])
    writer.writerow([f"{info}/RECORD", "", ""])
    members[f"{info}/RECORD"] = records.getvalue().encode()
    with zipfile.ZipFile(wheel, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, content in members.items():
            entry = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            archive.writestr(entry, content)
    profile = output / "presentation.rs"
    shutil.copyfile(ROOT / "crates/carbonplot-core/src/presentation.rs", profile)
    manifest = {
        "version": version, "abi": 1, "wheel": wheel.name,
        "sha256": hashlib.sha256(wheel.read_bytes()).hexdigest(),
        "extension_sha256": hashlib.sha256(binary).hexdigest(),
        "presentation_sha256": hashlib.sha256(profile.read_bytes()).hexdigest(),
        "python_min": [3, 10], "python_tag": "cp310-abi3", "platform": "win_amd64",
        "built_with_python": sys.version.split()[0],
        "rustflags": environment["RUSTFLAGS"],
        "source_commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "source_tree_dirty": bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT)),
    }
    (output / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return wheel


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    print(package(parser.parse_args().output.resolve()))
