"""Hash-pinned read-only extraction. Never writes to or executes in Datenburg."""
from pathlib import Path
from hashlib import sha256
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src')
HASHES = {
    'carbon_plot_3d.rs': '1c2afd39ec45302f2afd3b32a011c7d57a809fe441df4235bf7f8291b0c7bb96',
    'carbon_plot_gpu3d.rs': '7efa13f0aea8bb488290ed8df603f2c08d342a1f5bf15fe72c06f82328d9abcc',
}
TEST_HASHES = {
    'test_carbon_plot_3d_raster_golden.py': 'f38d0865ef387c7775ec08806dabb9c00f59c19e6e6ef164dea2573de4d87981',
    'test_carbon_plot_3d_retention.py': 'd98433c2fbc557e1007271f5eb402323d0b2ae61ad784e039a47ae6dbbfc2279',
    'test_carbon_gpu3d_payload.py': 'e71667038aed336690d54569d82936f29878dbd8901385db2a73a8fe127deba4',
    'test_carbon_plot_3d.py': '7ec4cd00931fcd1b83bcc14abf1ceee193415b34d0881af006c55f68282fb181',
    'test_carbon_plot_stability.py': 'b37ef79b63cde5a7e2c2ec038569d37be0e24194494183dbc1694c154841ab4d',
}
for name, digest in TEST_HASHES.items():
    assert sha256((SOURCE.parents[2] / 'tests' / name).read_bytes()).hexdigest() == digest, name

def part(name, start, end):
    p = SOURCE / name
    assert sha256(p.read_bytes()).hexdigest() == HASHES[name], p
    return (f'// Source: {p.as_posix()}:{start}-{end}\n'
            f'// Source file SHA-256: {HASHES[name]}\n' +
            '\n'.join(p.read_text(encoding='utf-8').splitlines()[start-1:end]) + '\n')

def output(path, content):
    p = ROOT / path
    # skip_children permits checking mod.rs before its children exist.
    formatted = subprocess.run(['rustfmt', '--edition', '2021', '--config', 'skip_children=true', '--emit', 'stdout'],
                               input=content, text=True, encoding='utf-8', capture_output=True, check=True).stdout
    if '--check' in sys.argv:
        assert p.read_text(encoding='utf-8') == formatted, p
    else:
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(formatted, encoding='utf-8', newline='\n')

def pure(s):
    import re
    s = re.sub(r'^\s*#\[(?:pyclass|pymethods|new|getter|pyo3\(.*\))\]\n', '\n', s, flags=re.M)
    s = s.replace('PyResult<', 'Result<')
    # All these signatures have a single successful return type.
    for ty in ['Self', 'Option<Vec<f64>>', '()', 'String']:
        s = s.replace(f'Result<{ty}>', f'Result<{ty}, String>')
    s = s.replace('PyValueError::new_err', 'String::from')
    s = s.replace("        py: Python<'_>,\n", '')
    s = s.replace('py.detach(|| self.prepare(camera, width, height, style, key))', 'self.prepare(camera, width, height, style, key)')
    s = s.replace("fn raster_frame<'py>(&mut self, py: Python<'py>) -> Result<Bound<'py, PyBytes>>", 'fn raster_frame(&mut self) -> Result<Vec<u8>, String>')
    s = s.replace('            py.detach(|| {', '            {').replace('            });\n        }\n        Ok(PyBytes::new(py, &f.rgba))', '            }\n        }\n        Ok(f.rgba.clone())')
    s = s.replace('.map_err(String::from)', '').replace('String::from(e.to_string())', 'e.to_string()')
    return s

LINTS = '// Preserve original expressions/control flow; ok_expect is in the source parity test.\n#![allow(clippy::collapsible_if, clippy::manual_range_contains, clippy::needless_range_loop, clippy::field_reassign_with_default, clippy::ok_expect)]\n'
shared = part('carbon_plot_3d.rs', 6, 296).replace('#[pyclass]\n', '')
topology = pure(part('carbon_plot_3d.rs', 297, 805))
raster = part('carbon_plot_3d.rs', 806, 1180)
api = pure(part('carbon_plot_3d.rs', 1181, 1448))
tests = part('carbon_plot_3d.rs', 1449, 1532)

def gpu():
    s = part('carbon_plot_gpu3d.rs', 1, 68)
    s = s.replace('use super::*;', 'use super::*;').replace('#[pyfunction]\n', '')
    s = s.replace("pub(crate) fn carbon_plot_gpu3d_payload<'py>(\n    py: Python<'py>, scene: PyRef<'py, CarbonPlotScene3D>, style_json: &str,\n) -> PyResult<(String, Bound<'py, PyBytes>)>", 'pub fn payload(\n    scene: &Scene3D, style_json: &str,\n) -> Result<(String, Vec<u8>), String>')
    s = s.replace('PyValueError::new_err', 'String::from')
    s = s.replace('let source = &*scene;\n    let (metadata, bytes) = py.detach(|| encode(source, &style));\n    Ok((metadata, PyBytes::new(py, &bytes)))', 'Ok(encode(scene, &style))')
    return s.replace('CarbonPlotScene3D', 'Scene3D').replace('//! Binary', '// Binary').replace('String::from(e.to_string())', 'e.to_string()')

# Oracle retains original global parallel calls, band calculation and single module layout.
oracle = LINTS + '#![allow(dead_code)]\n' + shared + topology + raster + api
oracle = oracle.replace('CarbonPlotScene3D', 'Scene3D')
import re
oracle = re.sub(r'(?m)^    (?:pub\(crate\) )?fn (from_json|new|camera_json|depth_ready|ensure_frame|labels_json|gpu_camera_json|navigate_json|frame_json|raster_frame|pick_json|statistics_json)\b', r'    pub fn \1', oracle)
oracle += '#[path="stage3c1_original_gpu.rs"]\npub mod gpu3d;\n'
output('tools/equivalence/src/stage3c1_original_scene.rs', oracle)
output('tools/equivalence/src/stage3c1_original_gpu.rs', gpu())

shared = shared.replace('CarbonPlotScene3D', 'Scene3D').replace('pub(crate)', 'pub')
shared = shared.replace('pub struct Scene3D {', 'pub struct Scene3D {\n    executor: crate::executor::Executor,')
topology = topology.replace('CarbonPlotScene3D', 'Scene3D').replace('crate::carbon_plot_axes::', 'crate::axes::')
topology = topology.replace('pub(crate) fn from_json(input: &str) -> Result<Self, String> {', '''pub fn from_json(input: &str) -> Result<Self, String> {
        Self::with_executor(input, crate::executor::Executor::with_available_workers().map_err(|e| e.to_string())?)
    }
    pub fn with_executor(input: &str, executor: crate::executor::Executor) -> Result<Self, String> {''')
topology = topology.replace('let mut result = Self {', 'let mut result = Self {\n            executor,')
for name in ['gpu_vertex_color', 'prepare']:
    topology = topology.replace(f'    fn {name}', f'    pub(super) fn {name}')
api = api.replace('CarbonPlotScene3D', 'Scene3D')
api = re.sub(r'(?m)^    fn ', '    pub fn ', api)
api = api.replace('crate::parallel::worker_count()', 'self.executor.worker_count()')
api = api.replace('raster_into(&job, f.width, f.height, bands)', 'raster_into(&job, f.width, f.height, bands, &self.executor)')
raster = raster.replace('bands: usize) ->', 'bands: usize, executor: &crate::executor::Executor) ->')
raster = raster.replace('crate::parallel::install(', 'executor.install(')
raster = re.sub(r'(?m)^(fn |struct |const )', r'pub(super) \1', raster)
# RasterJob and Geo are constructed by sibling api/tests; Band stays internal in practice.
raster = re.sub(r'(?ms)(pub\(super\) struct [^{]+\{)(.*?)(^})',
                lambda m: m[1] + re.sub(r'(?m)^    ([a-z_]+): ', r'    pub(super) \1: ', m[2]) + m[3], raster)
tests = tests.replace('CarbonPlotScene3D', 'Scene3D')
tests = tests.replace('frame.height, 1)', 'frame.height, 1, &scene.executor)').replace('frame.height, bands)', 'frame.height, bands, &scene.executor)')
output('crates/carbonplot-core/src/scene3d/mod.rs', LINTS + shared + '\nmod topology;\nmod api;\nmod raster;\nuse raster::*;\n#[path="../gpu3d.rs"]\npub mod gpu3d;\n' + tests)
output('crates/carbonplot-core/src/scene3d/topology.rs', 'use super::*;\n' + topology)
output('crates/carbonplot-core/src/scene3d/raster.rs', 'use super::*;\n' + raster)
output('crates/carbonplot-core/src/scene3d/api.rs', 'use super::*;\n' + api)
output('crates/carbonplot-core/src/gpu3d.rs', gpu())
print('PASS: stage3c1 source hashes and rustfmt-normalized boundary extraction')
