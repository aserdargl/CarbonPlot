"""Verify adapted transport/catalog bodies against read-only frozen Datenburg sources."""
from hashlib import sha256
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
SOURCE = Path("D:/MySoftware/Datenburg/rust/datenburg_accel/src")
PINS = {
    "carbon_plot_transport.rs": "d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037",
    "graphcalc_worksheet/units.rs": "03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68",
}
# Keep literals intact while ignoring rustfmt whitespace and source comments.
TOKEN = re.compile(r'//[^\n]*|"(?:\\.|[^"\\])*"|\'(?:\\.|[^\'\\\n])\'|[A-Za-z_][A-Za-z_0-9]*|[^\s]')


def tokens(text):
    return [m[0] for m in TOKEN.finditer(text) if not m[0].startswith("//")]


def functions(text):
    result = {}
    for match in re.finditer(r"\bfn (\w+)\s*(?:<[^\n]*?>)?\(", text):
        start = text.index("{", match.start())
        depth = 0
        for token in TOKEN.finditer(text, start):
            if token[0] == "{":
                depth += 1
            elif token[0] == "}":
                depth -= 1
                if depth == 0:
                    result[match[1]] = tokens(text[start:token.end()])
                    break
    return result


def main():
    for name, digest in PINS.items():
        assert sha256((SOURCE / name).read_bytes()).hexdigest() == digest, name
    def formatted_source(name):
        return subprocess.run(
            ["rustfmt", "--edition", "2021", "--emit", "stdout", "--config", "skip_children=true"],
            input=(SOURCE / name).read_text("utf-8"), text=True, encoding="utf-8",
            capture_output=True, check=True,
        ).stdout
    original_transport = functions(formatted_source("carbon_plot_transport.rs"))
    transport = functions((ROOT / "crates/carbonplot-py/src/transport.rs").read_text("utf-8"))
    for name in ("__len__", "__getitem__", "attach_points", "from_python", "fingerprint", "convert", "to_python", "to_python_render", "restore"):
        assert transport[name] == original_transport[name], name
    original_catalog = functions(formatted_source("graphcalc_worksheet/units.rs"))
    catalog = functions((ROOT / "crates/carbonplot-py/src/unit_catalog.rs").read_text("utf-8"))
    for name, body in catalog.items():
        assert body == original_catalog[name], name
    print(f"PASS: 9 transport bodies + {len(catalog)} host catalog bodies; frozen source SHA-256")


if __name__ == "__main__":
    main()
