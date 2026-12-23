import inspect
import json
from pathlib import Path

import carbonplot_native as native
import pytest

CONTRACT = json.loads(Path(__file__).with_name("api_contract.json").read_text("utf-8"))
DEFERRED = set()


def test_nine_capabilities():
    names = set(CONTRACT["Serbest fonksiyonlar"]) | (set(CONTRACT) - {"Serbest fonksiyonlar"})
    assert len(names) == 9
    metadata = {"carbonplot_abi_version", "carbonplot_version", "carbonplot_capabilities"}
    # An installed wheel nests the extension in a package of the same name.
    public = {n for n in dir(native) if not n.startswith("_")} - {native.__name__}
    assert public == names | metadata
    assert set(native.carbonplot_capabilities()) == names


@pytest.mark.parametrize("owner,name,contract", [
    (owner, name, contract)
    for owner, methods in CONTRACT.items() for name, contract in methods.items()
])
def test_contract(owner, name, contract):
    target = native if owner == "Serbest fonksiyonlar" else getattr(native, owner)
    if name in DEFERRED:
        assert not hasattr(target, name)
        return
    member = getattr(target, name)
    if contract["getter"]:
        assert inspect.isgetsetdescriptor(member)
        return
    if name == "__new__":
        member = target
    signature = inspect.signature(member)
    params = [p for p in signature.parameters.values() if p.name != "self"]
    assert [p.name for p in params] == contract["args"]
    defaults = {
        "main_plot_style": {"names": None},
        "main_plot_style_json": {"names": None},
        "main_plot_markers": {"clip_margin": None},
        "main_plot_path": {"clip_margin": None},
        "main_plot_screen_key": {"data_layer": False},
        "legend_order": {"selected": None, "first": True},
        "frame_json": {"vector": False},
    }.get(name, {})
    assert {p.name: p.default for p in params if p.default is not inspect.Parameter.empty} == defaults
    assert all(p.kind == inspect.Parameter.POSITIONAL_OR_KEYWORD for p in params)
