"""The type stub lists the same public names and parameters as the module."""

import ast
import inspect
from pathlib import Path

import carbonplot_native as native

STUB = Path(__file__).parents[1] / "crates/carbonplot-py/carbonplot_native.pyi"


def test_stub_matches_the_module():
    tree = ast.parse(STUB.read_text("utf-8"))
    declared = {n.name: n for n in tree.body if isinstance(n, (ast.FunctionDef, ast.ClassDef))}
    # An installed wheel nests the extension in a package of the same name.
    public = {n for n in dir(native) if not n.startswith("_")} - {native.__name__}
    assert set(declared) == public

    def check(member, node):
        if inspect.isgetsetdescriptor(member):
            assert [d.id for d in node.decorator_list] == ["property"]
            return
        names = [a.arg for a in node.args.args if a.arg != "self"]
        actual = [p for p in inspect.signature(member).parameters.values() if p.name != "self"]
        assert [p.name for p in actual] == names, node.name
        defaults = [ast.literal_eval(d) for d in node.args.defaults]
        assert [p.default for p in actual if p.default is not p.empty] == defaults, node.name

    for name, node in declared.items():
        owner = getattr(native, name)
        if isinstance(node, ast.FunctionDef):
            check(owner, node)
            continue
        methods = {n.name: n for n in node.body if isinstance(n, ast.FunctionDef)}
        check(owner, methods.pop("__init__"))
        assert set(methods) == {n for n in vars(owner) if not n.startswith("_")}
        for method, definition in methods.items():
            check(getattr(owner, method), definition)
