# P15/P16 tight-axis refresh, 2026-11-16

Ported Datenburg `4f0cf9f..21f534e` main 2D bounds policy into the independent core:
`tight_bounds`, snapshot/reframe `Result` propagation, finite-span validation and
the `tight_bounds` acknowledgement. Both core layout style paths propagate errors;
the existing PyO3 `value_error` mapping already exposes them correctly.
The published downstream P15 axes patch is also incorporated in `axes.rs`, so
workbook `tight_bounds` requests retain linear/log, stack and secondary-axis policy.

Validation: 104 Rust core tests (including three focused regressions), 234 Python
tests, original legacy-extension comparisons and exact Qt codec comparison.
Frozen raster fixture SHA-256:
`4881835369A9DEC72998ED4AF3A2B365414DBBCA2FC7197FE763CEE503B9B943`.
The ten original raster cases remain unchanged. Build offline with the existing
`scripts/package_py.py --output <scratch>` using the Datenburg venv Python `-B`;
no setup or dependency download. ABI/version policy is in `API_CONTRACT.md`.
Downstream integration evidence is recorded in Datenburg's
`docs/carbonplot-p15-refresh-2026-11-16.md`.
