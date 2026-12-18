use sha2::{Digest, Sha256};
use std::{env, fs, io, path::Path};

const GOLDEN: &str = "carbon_plot_3d_raster_golden.json";
const GOLDEN_SHA: &str = "4881835369a9dec72998ed4af3a2b365414dbbca2fc7197fe763cee503b9b943";

fn invalid(path: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}", path.display()),
    )
}

fn pinned_bytes(path: &Path, digest: &str) -> io::Result<Vec<u8>> {
    let contents = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&contents)) != digest {
        return Err(invalid(path, "SHA-256 mismatch"));
    }
    Ok(contents)
}

fn verify(datenburg: &Path, carbonplot: &Path) -> io::Result<()> {
    let source_root = datenburg.join("rust/datenburg_accel/src");
    let core = carbonplot.join("crates/carbonplot-core/src");
    let equivalents = carbonplot.join("tools/equivalence/src");
    let specs = [
        (
            "accurate_numeric.rs",
            "numeric",
            8,
            64,
            "95da3eef1f9afeefc5879860d9184759ca3e253042f83469ca90c32fc51e2812",
        ),
        (
            "plot_distribution.rs",
            "distribution",
            5,
            203,
            "219488d61bf9718ba95a1a2b3f3529d2f309c7bb1517663065aa6478fce7fce3",
        ),
    ];
    for (file, module, first, last, hash) in specs {
        let text = String::from_utf8(pinned_bytes(&source_root.join(file), hash)?)
            .map_err(io::Error::other)?
            .replace("\r\n", "\n");
        let lines: Vec<_> = text.split_inclusive('\n').collect();
        let body = lines[first - 1..last].concat();
        // The provenance header names the original workspace, wherever the bytes are stored now.
        let header = format!(
            "// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/{file}:{first}-{last}\n// Source file SHA-256: {hash}\n"
        );
        let oracle = equivalents.join(format!("original_{module}.rs"));
        if fs::read_to_string(&oracle)?.replace("\r\n", "\n") != header + &body {
            return Err(invalid(&oracle, "frozen source slice differs"));
        }
        let production = core.join(format!("{module}.rs"));
        let content = fs::read_to_string(&production)?.replace("\r\n", "\n");
        let production_body = if module == "distribution" {
            body.replace("pub(crate) fn", "pub fn").replace(
                "Result<serde_json::Value, String>",
                "Result<serde_json::Value, crate::Error>",
            )
        } else {
            body
        };
        if !content.contains(&production_body) {
            return Err(invalid(&production, "production source body differs"));
        }
        if module == "distribution" && !content.contains(&lines[245..271].concat()) {
            return Err(invalid(&production, "original distribution tests differ"));
        }
    }
    let fixture = carbonplot.join("fixtures").join(GOLDEN);
    if pinned_bytes(&fixture, GOLDEN_SHA)? != fs::read(datenburg.join("tests/data").join(GOLDEN))? {
        return Err(invalid(&fixture, "frozen raster fixture bytes differ"));
    }
    println!("PASS: source SHA-256; oracle slices exact; production bodies exact except documented boundaries; original distribution tests exact; frozen fixture SHA-256/bytes unchanged");
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: verify_sources <frozen-datenburg-root> [carbonplot-root]",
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
