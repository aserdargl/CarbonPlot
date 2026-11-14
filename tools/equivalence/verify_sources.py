"""Read-only source/fixture verification; all paths are rooted explicitly."""
from hashlib import sha256
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path("D:/MySoftware/Datenburg/rust/datenburg_accel/src")
SPECS = [
    ("accurate_numeric.rs", "numeric", 8, 64,
     "95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812"),
    ("plot_distribution.rs", "distribution", 5, 203,
     "219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3"),
]
for filename, module, start, end, expected in SPECS:
    source = SOURCE / filename
    assert sha256(source.read_bytes()).hexdigest() == expected, filename
    body = "".join(source.read_text(encoding="utf-8").splitlines(keepends=True)[start - 1:end])
    header = f"// Source: {source.as_posix()}:{start}-{end}\n// Source file SHA-256: {expected}\n"
    oracle = ROOT / "tools/equivalence/src" / f"original_{module}.rs"
    assert oracle.read_text(encoding="utf-8") == header + body, oracle
    if module == "distribution":
        body = body.replace("pub(crate) fn", "pub fn").replace(
            "Result<serde_json::Value, String>", "Result<serde_json::Value, crate::Error>")
    production = ROOT / "crates/carbonplot-core/src" / f"{module}.rs"
    assert body in production.read_text(encoding="utf-8"), production

source = SOURCE / "plot_distribution.rs"
tests = "".join(source.read_text(encoding="utf-8").splitlines(keepends=True)[245:271])
assert tests in (ROOT / "crates/carbonplot-core/src/distribution.rs").read_text(encoding="utf-8")
fixture = ROOT / "fixtures/carbon_plot_3d_raster_golden.json"
assert sha256(fixture.read_bytes()).hexdigest() == "4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943"
assert fixture.read_bytes() == Path("D:/MySoftware/Datenburg/tests/data/carbon_plot_3d_raster_golden.json").read_bytes()
print("PASS: source SHA-256; oracle slices exact; production bodies exact except documented boundaries; original distribution tests exact; frozen fixture SHA-256/bytes unchanged")
