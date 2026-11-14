"""Port the original NumPy picking input recipe without importing Datenburg.

Writes transient inputs in CarbonPlot/target, never modifies frozen fixtures.
Requires NumPy; PCG64/default_rng and draw order match the source test.
"""
import json
from hashlib import sha256
from pathlib import Path
import numpy as np

source = Path('D:/MySoftware/Datenburg/tests/test_carbon_plot_picking.py')
assert sha256(source.read_bytes()).hexdigest() == '1e21587b828c9f50ed2bde9a18545c2136abdbd8c496a34fa39596220cc67c37'

cases = []
for kind in ['random', 'sorted', 'vertical', 'coincident', 'high_origin', 'gaps', 'log_values']:
    for count in [255, 256, 4096]:
        rng = np.random.default_rng(413)
        x, y = rng.normal(size=(2, count))
        if kind == 'sorted':
            x.sort()
        elif kind == 'vertical':
            x.fill(0.)
        elif kind == 'coincident':
            x.fill(0.); y.fill(0.)
        elif kind == 'high_origin':
            x = 1e12 + x * .01; y = -1e12 + y * .01
        elif kind == 'gaps':
            x[::7] = np.nan; y[::11] = np.nan
        elif kind == 'log_values':
            x = np.log10(np.exp(x)); y = np.log10(np.exp(y))
        def plain(a):
            return [float(v) if np.isfinite(v) else None for v in a]
        request = {'config': {'plot_type': 1}, 'entries': [
            {'x': plain(x), 'y': plain(y)}, {'x': plain(x[::-1]), 'y': plain(y[::-1])}]}
        domain = [float(np.nanmin(x)), float(np.nanmax(x)), float(np.nanmin(y)), float(np.nanmax(y))]
        queries = []
        for rect in [[40., 20., 760., 500.], [0., 0., -760., 250.], [100., -20., 0., 500.]]:
            for _ in range(32):
                pos = rng.uniform([-40., -40.], [840., 560.]).tolist()
                radius = float(rng.choice([0., 1., 10., 50., -10., 1000.]))
                queries.append([domain, rect, pos, radius])
        for d in [domain, domain[::-1], [0., 1e-15, 0., 1e-15]]:
            queries.append([d, [0., 0., 600., 400.], [300., 200.], 10.])
        cases.append({'kind': kind, 'count': count, 'request': request, 'queries': queries})
path = Path(__file__).resolve().parents[2] / 'target/stage3a_inputs.json'
path.parent.mkdir(exist_ok=True)
path.write_text(json.dumps(cases, allow_nan=False), encoding='utf-8')
print(f'PASS: NumPy {np.__version__}; seed=413; {len(cases)} cases, 2079 queries; {path}')
