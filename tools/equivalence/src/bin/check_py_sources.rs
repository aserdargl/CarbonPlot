use proc_macro2::{Delimiter, TokenStream, TokenTree};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
};

const TRANSPORT: &str = "carbon_plot_transport.rs";
const UNITS: &str = "graphcalc_worksheet/units.rs";
const PINS: [(&str, &str); 2] = [
    (
        TRANSPORT,
        "d62ef65d551f0a5fb6c221efa8d6ecfd63d3c278bce4675ce4f6246bbca46037",
    ),
    (
        UNITS,
        "03ef48dd36549962ebb9121b47b0f8ed48f0215c78b386f7a420b91abc6aeb68",
    ),
];
const TRANSPORT_FUNCTIONS: &[&str] = &[
    "__len__",
    "__getitem__",
    "attach_points",
    "from_python",
    "fingerprint",
    "convert",
    "to_python",
    "to_python_render",
    "restore",
];

fn formatted_source(path: &Path, contents: &[u8]) -> io::Result<String> {
    let mut formatter = Command::new("rustfmt")
        .args([
            "--edition",
            "2021",
            "--emit",
            "stdout",
            "--config",
            "skip_children=true",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    formatter
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(contents)?;
    let result = formatter.wait_with_output()?;
    if !result.status.success() {
        return Err(io::Error::other(format!(
            "{}: {}",
            path.display(),
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    String::from_utf8(result.stdout).map_err(io::Error::other)
}

fn functions(source: &str) -> io::Result<BTreeMap<String, String>> {
    fn collect(stream: TokenStream, bodies: &mut BTreeMap<String, String>) {
        let tokens: Vec<_> = stream.into_iter().collect();
        for (index, token) in tokens.iter().enumerate() {
            if let TokenTree::Group(group) = token {
                collect(group.stream(), bodies);
                continue;
            }
            if !matches!(token, TokenTree::Ident(keyword) if keyword == "fn") {
                continue;
            }
            let Some(TokenTree::Ident(name)) = tokens.get(index + 1) else {
                continue;
            };
            let body = tokens[index + 2..]
                .iter()
                .take_while(
                    |token| !matches!(token, TokenTree::Punct(punct) if punct.as_char() == ';'),
                )
                .find_map(|token| match token {
                    TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => Some(group),
                    _ => None,
                });
            if let Some(body) = body {
                bodies.insert(name.to_string(), body.stream().to_string());
            }
        }
    }

    let stream = source
        .parse::<TokenStream>()
        .map_err(|error| io::Error::other(error.to_string()))?;
    let mut bodies = BTreeMap::new();
    collect(stream, &mut bodies);
    Ok(bodies)
}

fn verify(source: &Path, carbonplot: &Path) -> io::Result<()> {
    let mut originals = BTreeMap::new();
    for (name, digest) in PINS {
        let path = source.join(name);
        let bytes = fs::read(&path)
            .map_err(|err| io::Error::new(err.kind(), format!("{}: {err}", path.display())))?;
        if format!("{:x}", Sha256::digest(&bytes)) != digest {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: SHA-256 mismatch", path.display()),
            ));
        }
        originals.insert(name, bytes);
    }
    let mut catalog_count = 0;
    for (original, adapted) in [(TRANSPORT, "transport.rs"), (UNITS, "unit_catalog.rs")] {
        let source = formatted_source(&source.join(original), &originals[original])?;
        let original_bodies = functions(&source)?;
        let adapted_path = carbonplot.join(if original == UNITS { "crates/carbonplot-core/src" } else { "crates/carbonplot-py/src" }).join(adapted);
        let adapted_bodies = functions(&fs::read_to_string(&adapted_path)?)?;
        let names: Vec<_> = if original == TRANSPORT {
            TRANSPORT_FUNCTIONS.to_vec()
        } else {
            catalog_count = adapted_bodies.len();
            adapted_bodies.keys().map(String::as_str).collect()
        };
        for name in names {
            if original_bodies
                .get(name)
                .is_none_or(|body| adapted_bodies.get(name) != Some(body))
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{}: function body differs: {name}", adapted_path.display()),
                ));
            }
        }
    }
    println!(
        "PASS: 9 transport bodies + {catalog_count} host catalog bodies; frozen source SHA-256"
    );
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: check_py_sources <frozen-datenburg-src> [carbonplot-root]",
        )
    };
    let source = args.next().ok_or_else(usage)?;
    let root = args
        .next()
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
    if args.next().is_some() {
        return Err(usage());
    }
    verify(Path::new(&source), &root)
}
