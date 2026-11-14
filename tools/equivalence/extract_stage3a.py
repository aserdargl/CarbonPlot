"""Reproducible read-only extraction. --check never writes generated files.

Only outputs under CarbonPlot; rustfmt changes formatting, not arithmetic.
The oracle retains String errors and source visibility. No Qt codec is compiled.
"""
from pathlib import Path
from hashlib import sha256
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src')
HASHES = {
    'coordinates': '2f8cd6847e47904caae98bcf4f781b042e038797a885c3797b46b77ecf206ebe',
    'labels': '283a777d3106a3f912d000e08beae04c4684d69bf2aac3cf74377800d1be1e6f',
    'picking': 'b9500fc743191c6670ee1c273cf73fd5c7271afd87a1d654092f0477e1046f8d',
    'navigation': 'a2aa95e855187f290d0a5f16aaeab868bf1ca120f2c9f917e06690ce3f3a2c72',
    'navigation_tests': 'c39564937cb49131e4ac616ec637461036576b840058317ce18bae50d953dbf9',
    'paint': '5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d',
}

def part(module, start, end):
    path = SOURCE / f'carbon_plot_{module}.rs'
    assert sha256(path.read_bytes()).hexdigest() == HASHES[module], path
    return (f'// Source: {path.as_posix()}:{start}-{end}\n'
            f'// Source file SHA-256: {HASHES[module]}\n' +
            '\n'.join(path.read_text(encoding='utf-8').splitlines()[start-1:end]) + '\n')

def output(path, content):
    formatted = subprocess.run(['rustfmt', '--edition', '2021', '--emit', 'stdout'],
                               input=content, text=True, capture_output=True, check=True).stdout
    path = ROOT / path
    if '--check' in sys.argv:
        assert path.read_text(encoding='utf-8') == formatted, path
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(formatted, encoding='utf-8', newline='\n')

for module, end in [('coordinates', 142), ('labels', 117), ('picking', 159)]:
    body = part(module, 1, end)
    # Oracle module aliases preserve the original import path verbatim.
    output(f'tools/equivalence/src/stage3a_original_{module}.rs', body)
    core = body.replace('pub(crate)', 'pub').replace('super::carbon_plot_paint', 'crate::paint')
    if module == 'coordinates':
        core = core.replace('Result<(), String>', 'Result<(), crate::Error>')
        core = core.replace('"Invalid CarbonPlot coordinate domain or viewport.".into()',
                            'crate::Error::Coordinates("Invalid CarbonPlot coordinate domain or viewport.".into())')
        core = core.replace('"Invalid CarbonPlot axis break.".into()',
                            'crate::Error::Coordinates("Invalid CarbonPlot axis break.".into())')
    output(f'crates/carbonplot-core/src/{module}.rs', core)

nav = part('navigation', 6, 23)
tests = part('navigation_tests', 1, 40)
output('tools/equivalence/src/stage3a_original_navigation.rs',
       'use super::carbon_plot_coordinates::Projection;\n' + nav +
       '#[cfg(test)]\nmod tests {\n' + tests + '}\n')
output('crates/carbonplot-core/src/navigation.rs',
       'use crate::coordinates::Projection;\n' + nav.replace('pub(crate)', 'pub').replace(
           'Result<Option<[f64; 4]>, String>', 'Result<Option<[f64; 4]>, crate::Error>') +
       '// Pure replacement for the PyO3 wrapper at carbon_plot_navigation.rs:25-29.\n'
       'pub fn carbon_plot_box_zoom(projection_json: &str, corners: [[f64; 2]; 2]) -> crate::Result<Option<[f64; 4]>> {\n'
       'let projection = serde_json::from_str(projection_json).map_err(|e| crate::Error::Coordinates(format!("Invalid CarbonPlot projection: {e}")))?;\n'
       'box_bounds(projection, corners)\n}\n' +
       '#[cfg(test)]\nmod tests {\n' + tests + '}\n')

paint = 'use serde_json::Value;\n' + part('paint', 4, 30).replace('#[pyo3::pyfunction]\n', '')
paint += part('paint', 45, 80) + part('paint', 184, 189)
# Pure clipped source-point selection: replace only calls to the byte encoder.
clip = part('paint', 205, 252).replace('clipped_typed_path', 'clipped_points').replace(
    ') -> Vec<u8>', ') -> Vec<Option<[f64; 2]>>').replace('return typed_path(points, d, r);',
    'return points.to_vec();').replace('encode_path(visible.into_iter(), d, r)', 'visible')
paint += clip
# Pure prefix of encode_path, stopping before QDataStream serialization.
elements = part('paint', 253, 279).replace('fn encode_path(', 'pub(crate) fn path_elements(').replace(
    ') -> Vec<u8>', ') -> (Vec<(i32, [f64; 2])>, usize)')
paint += elements + '    (elements, last_move)\n}\n'
paint += part('paint', 294, 445)
# Preserve legacy lint-triggering bodies rather than refactor them.
allow = '#![allow(clippy::type_complexity, clippy::too_many_arguments, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::identity_op, clippy::items_after_test_module)]\n'
output('tools/equivalence/src/stage3a_original_paint.rs', allow + paint.replace('fn heatmap_colors(', 'pub(crate) fn heatmap_colors('))
output('crates/carbonplot-core/src/paint.rs', allow + paint.replace('pub(crate)', 'pub').replace(
    'fn heatmap_colors(', 'pub fn heatmap_colors('))
print('PASS: stage3a source hashes, extracted bodies, boundary substitutions and rustfmt')
