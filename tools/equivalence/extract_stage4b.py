"""Read Datenburg only; reproduce the codec and independent source oracle."""
from pathlib import Path
from hashlib import sha256
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs')
HASH = '5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d'
assert sha256(SOURCE.read_bytes()).hexdigest() == HASH
for relative, digest in {
    'rust/datenburg_accel/src/carbon_plot_layout.rs': '1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35',
    'tests/test_carbon_plot_native_transport.py': 'ffded4761119ef3deb94a275462547faa03ba3bb4fee2fad91f948910fd3a522',
    'tests/test_carbon_plot_dense_markers.py': '72699941714c8c6b52b58f01f37b31a9b68fa0ec7e6ff4b8e539494fb654d659',
    'tests/test_carbon_plot_render_parity.py': '50cd51d54081d9235f4e597f6cb993260d09eb5babf227547930ce4c3fdedef3',
    'plot/plot_carbon_canvas.py': '243678c25fe73fbe22354c0a3f6261d34e123afd3bfde42fe2178a4797a7dc9e',
}.items():
    assert sha256((Path('D:/MySoftware/Datenburg') / relative).read_bytes()).hexdigest() == digest, relative
lines = SOURCE.read_text('utf-8').splitlines()

def part(first, last):
    return (f'// Source: {SOURCE.as_posix()}:{first}-{last}\n'
            f'// Source file SHA-256: {HASH}\n' + '\n'.join(lines[first-1:last]) + '\n')

def output(path, content):
    result = subprocess.run(['rustfmt', '--edition', '2021', '--emit', 'stdout'],
                            input=content, text=True, capture_output=True, check=True).stdout
    path = ROOT / path
    if '--check' in sys.argv:
        assert path.read_text('utf-8') == result, path
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(result, encoding='utf-8', newline='\n')

header = '#![forbid(unsafe_code)]\n#![allow(clippy::type_complexity, clippy::manual_is_multiple_of)]\nuse serde_json::Value;\n'
codec = header + 'use carbonplot_core::paint::{mapped, path_elements, clipped_points};\n'
codec += part(82, 183).replace('pub(crate)', 'pub')
codec += part(190, 204).replace('pub(crate)', 'pub')
codec += '''/// Encode the core's complete clipped point sequence without changing vertices.
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_paint.rs:205-279
// Source file SHA-256: 5ea3bb9cf0628819f64cd332a55a64646b4b41c6a742295b0acd5d9012461b2d
pub fn clipped_typed_path(points: &[Option<[f64;2]>], d:[f64;4], r:[f64;4], margin:f64)->Vec<u8> {
    typed_path(&clipped_points(points,d,r,margin),d,r)
}
/// Map core points, retaining Qt duplicate/move semantics in core path_elements.
pub fn encode_path(points: impl Iterator<Item=Option<[f64;2]>>,d:[f64;4],r:[f64;4])->Vec<u8> {
    let (elements,last_move)=path_elements(points,d,r);
    encode_elements(&elements,last_move)
}
/// Serialize neutral core elements and last move index as QDataStream bytes.
pub fn encode_elements(elements: &[(i32,[f64;2])],last_move:usize)->Vec<u8> {
'''
codec += part(280, 292).replace('in &elements', 'in elements')  # borrowed slice boundary
output('crates/carbonplot-qt-codec/src/lib.rs', codec)
output('tools/equivalence/src/stage4b_original.rs', header + part(82, 292))
print('PASS: stage4b source SHA-256 and codec/oracle extraction')
