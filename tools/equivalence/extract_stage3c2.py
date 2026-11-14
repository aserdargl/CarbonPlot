from pathlib import Path
from hashlib import sha256
import subprocess, sys, re
ROOT=Path(__file__).resolve().parents[2]
SOURCE=Path('D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_science.rs')
HASH='3ab4066f2e10435f58d1631a4b9c16a4bfa586a62c62ef9602ad379e6d97ddbe'
assert sha256(SOURCE.read_bytes()).hexdigest()==HASH
for name,digest in [('test_carbon_plot_science.py','1c76b399bb1ca45a6662c7140fafc870f80ca32508fbbbb8874f87b7b9f9c0f5'),('test_carbon_plot_all_types.py','f46ddf5344a6da03caa01d96ba6a66013446e4ecb62cede934305da8c25fde13')]:
    assert sha256((SOURCE.parents[3]/'tests'/name).read_bytes()).hexdigest()==digest
lines=SOURCE.read_text(encoding='utf-8').splitlines()
def part(a,b):
    return f'// Source: {SOURCE.as_posix()}:{a}-{b}\n// Source file SHA-256: {HASH}\n'+'\n'.join(lines[a-1:b])+'\n'
def output(path,s):
    s=subprocess.run(['rustfmt','--edition','2021','--emit','stdout','--config','skip_children=true'],input=s,text=True,encoding='utf-8',capture_output=True,check=True).stdout
    p=ROOT/path
    if '--check' in sys.argv: assert p.read_text(encoding='utf-8')==s,p
    else:
        p.parent.mkdir(parents=True,exist_ok=True)
        p.write_text(s,encoding='utf-8',newline='\n')
stage=next((a for a in sys.argv[1:] if not a.startswith('--')),'all')
shared=part(13,110).replace('crate::accurate_numeric','crate::numeric')
groups=part(111,607)
# Visibility only: sibling fit module reads the parsed owned samples.
groups=re.sub(r'^(fn (?:parse_raw_series|aggregate_replicates)|struct Raw(?:Point|Series))',r'pub(super) \1',groups,flags=re.M)
groups=re.sub(r'^    (col_index|x_label|x|y|raw_y|share_pct|name|enabled|points):',r'    pub(super) \1:',groups,flags=re.M)
fits=part(608,1450)
fits=fits.replace('fn compute_series_fits(', 'pub(super) fn compute_series_fits(')
fits=fits.replace('fn fit_arrhenius_series(\n','pub(super) fn fit_arrhenius_series(\n    units: &dyn crate::units::UnitResolver,\n')
fits=fits.replace('pub(super) fn compute_series_fits(\n','pub(super) fn compute_series_fits(\n    units: &dyn crate::units::UnitResolver,\n')
fits=fits.replace('fit_arrhenius_series(&xs,','fit_arrhenius_series(units, &xs,')
fits=fits.replace('crate::graphcalc_worksheet::units::temperature_unit_kelvin_affine(x_unit)','units.temperature_affine(x_unit).map(|a| (a.scale(), a.offset()))')
field=part(1451,2289).replace('fn compute_contour_scene(', 'pub(super) fn compute_contour_scene(').replace('fn compute_surface_3d_scene(', 'pub(super) fn compute_surface_3d_scene(')
entry=part(2290,2374).replace('pub(crate) fn compute_science_plan(request: &Value) -> Result<Value, String>', 'pub fn compute_science_plan(request: &Value, units: &dyn crate::units::UnitResolver) -> crate::Result<Value>')
entry=entry.replace('compute_series_fits(\n','compute_series_fits(\n            units,\n')
tests=part(2375,2575)
# Local test wrapper keeps original test requests and expectations unchanged.
tests=tests.replace('use super::*;', '''use super::*;
    use crate::science::test_units::ScienceTestUnits;
    fn compute_science_plan(request: &Value) -> crate::Result<Value> {
        super::compute_science_plan(request, &ScienceTestUnits)
    }
''',1)
tests=tests.replace('use super::*;\n\n    #[test]\n    fn arrhenius_rejects', 'use super::*;\n    use crate::science::test_units::ScienceTestUnits;\n\n    #[test]\n    fn arrhenius_rejects')
tests=tests.replace('fit_arrhenius_series(', 'fits::fit_arrhenius_series(&ScienceTestUnits, ')
header='//! Scientific plans; source arithmetic and JSON field order are preserved.\n#![allow(clippy::manual_range_contains)]\n'
mods='mod groups;\nuse groups::*;\n'
if stage in ['fits','all']: mods+='mod fits;\nuse fits::*;\n'
if stage=='all': mods+='mod field;\nuse field::*;\n#[cfg(test)]\nmod test_units;\n'
else: header+='#![allow(dead_code, unused_imports)]\n'
output('crates/carbonplot-core/src/science/mod.rs',header+mods+shared+(entry+tests if stage=='all' else ''))
output('crates/carbonplot-core/src/science/groups.rs','use super::*;\n'+groups)
if stage in ['fits','all']: output('crates/carbonplot-core/src/science/fits.rs','// Preserve source loop/index arithmetic.\n#![allow(clippy::needless_range_loop)]\nuse super::*;\n'+fits)
if stage=='all':
    output('crates/carbonplot-core/src/science/field.rs','// Preserve source loop/index arithmetic and tuple schema.\n#![allow(clippy::needless_range_loop, clippy::type_complexity)]\nuse super::*;\n'+field)
    probe=(ROOT/'tools/equivalence/science_probe.rs.inc').read_text(encoding='utf-8-sig')
    output('tools/equivalence/src/stage3c2_original.rs','#![allow(dead_code)]\n'+part(13,2374)+probe)
    output('tools/equivalence/src/stage3c2_production.rs','#![allow(dead_code)]\n'+shared+groups+fits+field+entry+probe)
print('PASS: stage3c2 extraction '+stage+'; pinned sources, explicit visibility/unit/API boundaries')
