"""Derive the Python method/argument inventory from API_CONTRACT.md's source signatures."""
import argparse
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]


def extract():
    document = (ROOT / "docs/API_CONTRACT.md").read_text("utf-8").split("## JSON alan sözlüğü")[0]
    sections = re.split(r"^## (.*)$", document, flags=re.M)
    api = {}
    for title, body in zip(sections[1::2], sections[2::2]):
        if title not in ("Serbest fonksiyonlar", "CarbonPlotLayout", "CarbonPlotWorkbook", "CarbonPlotScene3D"):
            continue
        entries = {}
        for match in re.finditer(r"```rust\s+fn (\w+)(?:<[^\n]*?>)?\((.*?)\)\s*->.*?```", body, re.S):
            name, parameters = match[1], match[2]
            args = [a for a in re.findall(r"\b(\w+)\s*:(?!:)", parameters) if a != "py"]
            following = body[match.end():].split("### ")[0]
            annotation = re.search(r"Python annotation: `([^`]+)`", following)
            attr = annotation[1] if annotation else ""
            entries["__new__" if name == "new" else name] = dict(args=args, getter="#[getter]" in attr, annotation=attr)
        api[title] = entries
    api["CarbonPlotLayout"]["main_transport_conversions"] = dict(args=[], getter=True, annotation="field getter")
    return api


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    arguments = parser.parse_args()
    destination = ROOT / "tests_py/api_contract.json"
    result = json.dumps(extract(), indent=2, ensure_ascii=False) + "\n"
    if arguments.check:
        assert destination.read_text("utf-8") == result
    else:
        destination.write_text(result, encoding="utf-8")
    print("PASS: API_CONTRACT Python inventory")
