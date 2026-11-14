"""Read-only Datenburg extraction; all generated files stay under CarbonPlot."""
from pathlib import Path
from hashlib import sha256
import re, subprocess, sys
ROOT = Path(__file__).resolve().parents[2]
SOURCE = Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src')
PYTHON_SOURCES = {
    'assignment_menu': '35a72a83663a52b93ff7d8db3ca330bdcc647ba68c3067db44d11055d1938aa7',
    'multiplot': 'b98ad56b4901cef2a2bf85cd64c3714ad0348394ee03fb22ffa35d971a71112a',
    'range_highlights': 'cd74c4f0988a3fc0e540aae515d7d0153a97a767374fd9774ee2f2a8e279f737',
    'series_management': '8560c1f4da610abcfa860975f808182fb9795f0a28a793971039169b72956fbc',
    'shared_horizontal': '794c43adeab5f7bb509ba9866d424e28b08e841fcc5eada84bd2f00b6c9723d3',
    'sheet_tabs': '798c1619ddb4194b005264ed5c068c526252d6d67b6f5071bfea664abada45f2',
}
for name, digest in PYTHON_SOURCES.items():
    p = SOURCE.parents[2] / 'tests' / f'test_carbon_plot_{name}.py'
    assert sha256(p.read_bytes()).hexdigest() == digest, p
def part(name, a, b):
    p = SOURCE / (name + '.rs')
    pinned = {'carbon_plot_layout':'1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35', 'carbon_plot_workbook':'5cd0d3f15faa284a5064593a5dec86844ca74ff09bfbb2dcee8a58234de76af6','carbon_plot_transport':'d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037'}
    assert sha256(p.read_bytes()).hexdigest() == pinned[name], p
    return f'// Source: {p.as_posix()}:{a}-{b}\n// Source file SHA-256: {sha256(p.read_bytes()).hexdigest()}\n' + '\n'.join(p.read_text(encoding='utf-8').splitlines()[a-1:b]) + '\n'
def output(path, s):
    s = subprocess.run(['rustfmt','--edition','2021','--emit','stdout','--config','skip_children=true'], input=s, text=True, encoding='utf-8', capture_output=True, check=True).stdout
    p = ROOT / path
    if '--check' in sys.argv: assert p.read_text(encoding='utf-8') == s, p
    else:
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(s, encoding='utf-8', newline='\n')
def neutral(s):
    s = re.sub(r'^\s*#\[(?:pyclass|pymethods|new|getter|pyo3\([^\n]*\))\]\n', '\n', s, flags=re.M)
    s = s.replace('use pyo3::exceptions::PyValueError;\n','').replace('use pyo3::prelude::*;\n','')
    s = s.replace('PyResult<', 'Result<').replace('PyValueError::new_err', 'message')
    # Result alias only replaces the former one-parameter PyResult.
    s = s.replace('Result<(), String>', 'std::result::Result<(), String>').replace('Result<Value, String>', 'std::result::Result<Value, String>').replace('Result<&mut Sheet, String>', 'std::result::Result<&mut Sheet, String>')
    for old,new in [('carbon_plot_coordinates','coordinates'),('carbon_plot_main','main_plot'),('carbon_plot_axes','axes'),('carbon_plot_science','science'),('carbon_plot_picking','picking'),('carbon_plot_paint','paint'),('carbon_plot_labels','labels'),('carbon_plot_3d','scene3d')]:
        s=s.replace('super::'+old, 'crate::'+new).replace('crate::'+old, 'crate::'+new)
    s=s.replace('super::carbon_plot::', 'crate::analysis::').replace('CarbonPlotScene3D','Scene3D')
    return s
stage=next((a for a in sys.argv[1:] if not a.startswith('--')), 'all')
boundary='type Result<T> = std::result::Result<T, String>;\nfn message(s: impl ToString) -> String { s.to_string() }\n'
w='carbon_plot_workbook'
# Localized menu labels stay in the future host adapter. Core emits commands.
menu='''    pub fn sheet_tab_commands(&self, id: &str) -> Vec<(String, bool)> {
        if !self.document.sheets.iter().any(|s| s.id == id) { return vec![]; }
        vec![("rename".into(), true), ("close".into(), self.document.sheets.len() > 1)]
    }
'''
tests=part(w,509,648).replace('CarbonPlotWorkbook','WorkbookCore')
tests=tests.replace('sheet_tab_menu(&first, "EN")','sheet_tab_commands(&first)').replace('sheet_tab_menu(&first, "TR")','sheet_tab_commands(&first)').replace('sheet_tab_menu("missing", "EN")','sheet_tab_commands("missing")')
tests=tests.replace('("rename".into(), "Rename".into(), true)', '("rename".into(), true)').replace('("close".into(), "Close".into(), false)', '("close".into(), false)').replace('("close".into(), "Kapat".into(), true)', '("close".into(), true)')
output('crates/carbonplot-core/src/workbook/model.rs',neutral(part(w,3,309)))
output('crates/carbonplot-core/src/workbook/ranges.rs',neutral(part(w,316,431)))
output('crates/carbonplot-core/src/workbook/mod.rs', boundary+'include!("model.rs");\ninclude!("ranges.rs");\n'+neutral(part(w,311,314)).replace('CarbonPlotWorkbook','WorkbookCore')+'impl WorkbookCore {\n'+menu+neutral(part(w,453,507)).replace('CarbonPlotWorkbook','WorkbookCore')+'\nimpl Default for WorkbookCore { fn default()->Self { Self::new() } }\n'+tests)
if stage=='workbook': sys.exit()
l='carbon_plot_layout'
points=part('carbon_plot_transport',14,32).replace('pub(crate)', 'pub').replace('CarbonPlotPoints','OwnedPoints')
points='use serde_json::Value;\n#[derive(Clone, Debug)]\n'+points+'''
    pub fn len(&self) -> usize { self.points.len() }
    pub fn is_empty(&self) -> bool { self.points.is_empty() }
    pub fn get(&self, index: usize) -> Option<Value> {
        let &(source, [x,y]) = self.points.get(index)?;
        Some(serde_json::json!({"x":x,"y":y,"raw_y":y,"source_index":source,
            "row_identity":self.identities.get(source),"col_index":source,"x_label":x.to_string()}))
    }
}
'''
output('crates/carbonplot-core/src/layout/points.rs',points)
output('crates/carbonplot-core/src/presentation.rs','use serde_json::Value;\npub fn presentation_profile(theme: &str) -> Value {\n'+part(l,863,894))
model=neutral(part(l,3,836))
output('crates/carbonplot-core/src/layout/model.rs',model)
output('crates/carbonplot-core/src/layout/tests.rs','use super::*;\n'+neutral(part(l,1814,2083)))
api=neutral(part(l,1652,1812)).replace('CarbonPlotLayout','LayoutCore')
api=api.replace('            main_transport_conversions: 0,\n','').replace('            main_points: Vec::new(),\n','').replace('            main_input_digest: None,\n','')
extra=''
if stage=='all':
    extra=neutral(part(l,918,951)+part(l,1085,1144)+part(l,1268,1651))
    extra=extra.replace('        self.main_input_digest = None;\n','')
    extra=extra.replace('pub fn axis_plan_json(&self, request_json: &str)', 'pub fn axis_plan_json(&self, request_json: &str, units: &dyn crate::units::UnitResolver)')
    extra=extra.replace('pub fn science_plan_json(&self, request_json: &str)', 'pub fn science_plan_json(&self, request_json: &str, units: &dyn crate::units::UnitResolver)')
    extra=extra.replace('compute_axis_plan(&request)', 'compute_axis_plan(&request, units)').replace('compute_science_plan(&request)', 'compute_science_plan(&request, units)')
    policy=extra
    output('crates/carbonplot-core/src/layout/policy.rs','use super::*;\nimpl LayoutCore {\n'+policy+'}\n')
    style=neutral(part(l,954,1012))
    style=style.replace("        py: Python<'_>,\n",'').replace("&Bound<'_, PyAny>",'Value').replace('Result<Py<PyAny>>','Result<Value>')
    style=style.replace('        self.main_input_digest = None;\n','')
    style=re.sub(r'        let (config|styles) = crate::carbon_plot_transport::from_python\([^\n]+\n','',style)
    start=style.index('        let output = crate::carbon_plot_transport::to_python_render')
    style=style[:start]+'        Ok(result.clone())\n    }\n'
    output('crates/carbonplot-core/src/layout/style.rs','use super::*;\nimpl LayoutCore {\n'+style+'}\n')
    extra='mod policy;\nmod retained;\nmod style;\npub mod points;\n'
fields='''pub struct LayoutCore {
    document: Document,
    main_request: Option<Value>, main_result: Option<Value>,
    main_paths: crate::main_plot::MainPaths,
    main_pick_index: Option<crate::picking::PickIndex>, main_generation: u64,
}
'''
if stage!='all':
    api=re.sub(r'            main_[^\n]+\n','',api)
    fields='pub struct LayoutCore { document: Document }\n'
output('crates/carbonplot-core/src/layout/mod.rs',boundary+'use crate::presentation::presentation_profile;\ninclude!("model.rs");\n'+neutral(part(l,895,915))+fields+'impl LayoutCore {\n'+api+'\nimpl Default for LayoutCore { fn default()->Self { Self::new() } }\n'+extra+'#[cfg(test)]\n#[path="tests.rs"] mod source_tests;\n')
if stage=='all':
    # Independent source-derived oracle, never imports production LayoutCore.
    output('tools/equivalence/src/stage3d_original_layout.rs','#![allow(dead_code)]\n'+boundary+'use crate::presentation::presentation_profile;\n'+model+neutral(part(l,895,915))+fields+'impl LayoutCore {\n'+api+'impl LayoutCore {\n'+policy+style+'}\n')
    workbook=neutral(part(w,1,431)).replace('CarbonPlotWorkbook','WorkbookCore')
    output('tools/equivalence/src/stage3d_original_workbook.rs','#![allow(dead_code)]\n'+boundary+workbook+'impl WorkbookCore {\n'+menu+neutral(part(w,453,507)))
    output('tools/equivalence/src/stage3d_original_presentation.rs','use serde_json::Value;\n'+part(l,852,894).replace('pub(crate)','pub'))
print('PASS: stage3d extraction '+stage)
