import carbonplot_native as native


def test_independent_metadata_matches_exports():
    assert native.carbonplot_abi_version() == 1
    assert native.carbonplot_version() == "0.1.0"
    capabilities = native.carbonplot_capabilities()
    assert len(capabilities) == len(set(capabilities)) == 9
    assert all(callable(getattr(native, name)) for name in capabilities)
    assert not hasattr(native, "acceleration_abi_version")
