"""Read-only, hash-pinned extraction; all generated files stay in CarbonPlot.

--check checks rustfmt-normalized full production/oracle copies without writing.
Optional stage: parser, analysis, grid, axes, helpers, main (test after each).
"""
from pathlib import Path
from hashlib import sha256
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src')
HASHES = {
    'carbon_plot.rs': 'c568bc6f3139ab5526a594f1e7abd752ab2e2b648814d2aa5e5fd1b9d977afd2',
    'carbon_plot_axes.rs': 'fa7da28aa8fd35298e3da67e690b350581e8f65b5e9b26c299205d3df3a222b6',
    'carbon_plot_main.rs': '46695c4469d545fd554725854c8cb4f5db96dcf462dafd694794864f5c4dedbf',
    'graphcalc_worksheet/units.rs': '03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68',
}
TEST_HASHES = {
    'test_carbon_plot_all_types.py': 'f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13',
    'test_carbon_plot_axes_scales.py': '1f6de7eb476f68f7724b6986cbba58c6297586dd6daba60928e94d1f4563812d',
}
for name, digest in TEST_HASHES.items():
    path = SOURCE.parents[2] / 'tests' / name
    assert sha256(path.read_bytes()).hexdigest() == digest, path

def part(file, start, end):
    path = SOURCE / file
    assert sha256(path.read_bytes()).hexdigest() == HASHES[file], path
    return (f'// Source: {path.as_posix()}:{start}-{end}\n'
            f'// Source file SHA-256: {HASHES[file]}\n' +
            '\n'.join(path.read_text(encoding='utf-8').splitlines()[start-1:end]) + '\n')

def output(path, content):
    formatted = subprocess.run(['rustfmt', '--edition', '2021', '--emit', 'stdout'],
                               input=content, text=True, encoding='utf-8', capture_output=True, check=True).stdout
    path = ROOT / path
    if '--check' in sys.argv:
        assert path.read_text(encoding='utf-8') == formatted, path
    else:
        path.write_text(formatted, encoding='utf-8', newline='\n')

# Local lint allowances preserve the source expressions and control flow.
LINTS = '''#![allow(clippy::collapsible_if)]
'''
ORACLE = '#![allow(dead_code)]\n'
ANALYSIS_PROBE = '''
// Test harness only: observe raw values before JSON maps nonfinite to null.
pub fn raw_probe(input: &str) -> Vec<u64> {
    let req: AnalyzeRequest = serde_json::from_str(input).unwrap();
    let r = analyze_matrix(req);
    let mut v = r.x_positions;
    for s in r.series {
        for p in s.points { v.extend([p.x,p.y,p.raw_y,p.share_pct]); }
        for p in s.smooth_points { v.extend(p); }
        v.extend(s.min_y); v.extend(s.max_y); v.push(s.sum_y);
    }
    for rows in [r.heatmap.cells,r.heatmap.raw_cells] {
        for row in rows { for cell in row { v.extend(cell); } }
    }
    v.extend([r.heatmap.min,r.heatmap.max]);
    for value in [r.kpi.min,r.kpi.max,r.kpi.mean,r.kpi.min_positive] { v.extend(value); }
    v.into_iter().map(f64::to_bits).collect()
}
pub fn pchip_probe(x: &[f64], y: &[f64], n: usize) -> Vec<u64> {
    monotone_pchip_curve(x,y,n).into_iter().flatten().map(f64::to_bits).collect()
}
'''
MAIN_PROBE = '''
// Test harness only: private numerical geometry before serde conversion.
pub fn raw_probe(x: &[f64], y: &[f64]) -> Vec<u64> {
    let mut v = Vec::new();
    for zero in [false,true] { v.extend(padded(y,zero));v.extend(padded_y(y,zero)); }
    if !y.is_empty() { let (edges,counts)=histogram(y); v.extend(edges);v.extend(counts.into_iter().map(|v|v as f64)); }
    if let Some(points)=fit(x,y) { for p in points { v.extend(p.into_iter().flatten()); } }
    v.into_iter().map(f64::to_bits).collect()
}
'''

def analysis(parser=False, oracle=False):
    if parser:
        return part('carbon_plot.rs', 1598, 1702).replace('fn parse_clipboard_text', 'pub fn parse_clipboard_text')
    s = part('carbon_plot.rs', 3, 875) + part('carbon_plot.rs', 876, 1702)
    s += part('carbon_plot.rs', 1703, 1720).replace('#[pyfunction]\n', '').replace('PyResult<String>', 'Result<String, String>' if oracle else 'crate::Result<String>')
    s = s.replace('PyValueError::new_err', 'String::from' if oracle else 'crate::Error::Analysis')
    s += part('carbon_plot.rs', 1721, 1923)
    s = s.replace('pub(super) fn range_text', 'pub fn range_text')
    if not oracle:
        s = s.replace('fn parse_clipboard_text', 'pub fn parse_clipboard_text')
    return (ORACLE if oracle else LINTS) + s

def axes(grid=False, oracle=False):
    s = part('carbon_plot_axes.rs', 1, 101)
    if grid:
        return s.replace('pub(crate)', 'pub')
    s += part('carbon_plot_axes.rs', 102, 663) + part('carbon_plot_axes.rs', 664, 927)
    s += part('carbon_plot_axes.rs', 928, 1417)
    if oracle:
        return ORACLE + s
    s = s.replace('pub(crate)', 'pub')
    s = s.replace('fn build_top_x_axis(\n', 'fn build_top_x_axis(\n    units: &dyn crate::units::UnitResolver,\n')
    s = s.replace('build_top_x_axis(\n            ', 'build_top_x_axis(\n            units,\n            ')
    s = s.replace('pub fn compute_axis_plan(request: &Value) -> Result<Value, String>',
                  'fn compute_axis_plan_impl(request: &Value, units: &dyn crate::units::UnitResolver) -> Result<Value, String>')
    s = s.replace('crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine(x_unit)',
                  'units.temperature_affine(x_unit).map(|a| (a.scale(), a.offset()))')
    s = s.replace('"unit_error": message,', '"unit_error": message.to_string(),')
    s = s.replace('crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine("°C")',
                  'units.temperature_affine("°C").map(|a| (a.scale(), a.offset()))')
    s += '''
/// Plan axes with the host's temperature catalog. Domain notes remain JSON.
pub fn compute_axis_plan(request: &Value, units: &dyn crate::units::UnitResolver) -> crate::Result<Value> {
    compute_axis_plan_impl(request, units).map_err(crate::Error::Axes)
}
'''
    tests = part('carbon_plot_axes.rs', 1418, 1633)
    tests = tests.replace('compute_axis_plan(&req)', 'compute_axis_plan(&req, &TestUnits)')
    tests = tests.replace('build_top_x_axis(', 'build_top_x_axis(&TestUnits, ')
    s += '\n#[cfg(test)]\nuse crate::test_units::TestUnits;\n' + tests
    return '#![allow(clippy::manual_range_contains)]\n' + s

def main(helpers=False, oracle=False):
    s = part('carbon_plot_main.rs', 1, 223)
    if helpers:
        s += part('carbon_plot_main.rs', 228, 228)
    if not helpers:
        s += part('carbon_plot_main.rs', 224, 533) + part('carbon_plot_main.rs', 534, 765) + part('carbon_plot_main.rs', 766, 954)
    if oracle:
        return ORACLE + s
    s = s.replace('crate::accurate_numeric', 'crate::numeric').replace('crate::plot_distribution', 'crate::distribution')
    s = s.replace('geometry_json(&numeric, mode == 5, entries.len())?',
                  'geometry_json(&numeric, mode == 5, entries.len()).map_err(|e| e.to_string())?')
    s = s.replace('pub(crate)', 'pub')
    if not helpers:
        for name in ['prepare', 'prepare_render', 'rename_series']:
            s = s.replace(f'pub fn {name}(', f'fn {name}_impl(')
        s += '''
pub fn prepare(request: &Value) -> crate::Result<Value> {
    prepare_impl(request).map_err(crate::Error::MainPlot)
}
pub fn prepare_render(request: &Value) -> crate::Result<(Value, MainPaths)> {
    prepare_render_impl(request).map_err(crate::Error::MainPlot)
}
pub fn rename_series(request: &mut Value, result: &mut Value, names: &[String]) -> crate::Result<()> {
    rename_series_impl(request, result, names).map_err(crate::Error::MainPlot)
}
'''
    return s

stage = next((a for a in sys.argv[1:] if not a.startswith('--')), 'all')
for names, module, content in [
    (['parser', 'analysis'], 'analysis', analysis(stage == 'parser')),
    (['grid', 'axes'], 'axes', axes(stage == 'grid')),
    (['helpers', 'main'], 'main_plot', main(stage == 'helpers')),
]:
    if stage == 'all' or stage in names:
        output(f'crates/carbonplot-core/src/{module}.rs', content)
if stage == 'all':
    for name, content in [('analysis', analysis(oracle=True)), ('axes', axes(oracle=True)), ('main', main(oracle=True))]:
        content += {'analysis': ANALYSIS_PROBE, 'main': MAIN_PROBE}.get(name, '')
        output(f'tools/equivalence/src/stage3b_original_{name}.rs', content)
    for name, content, probe in [('analysis', analysis(), ANALYSIS_PROBE), ('main', main(), MAIN_PROBE)]:
        output(f'tools/equivalence/src/stage3b_production_{name}.rs', content + probe)
    output('tools/equivalence/src/stage3b_original_units.rs', ORACLE + part('graphcalc_worksheet/units.rs', 7, 773))
print(f'PASS: stage3b extraction {stage}; hash-pinned source slices and explicit boundary adaptations')
