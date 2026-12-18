//! Generate the embedded unit catalog from a Datenburg source checkout.
use sha2::{Digest, Sha256};
use std::{env, fs, io, path::Path, path::PathBuf};

const SOURCE: &str = "rust/datenburg_accel/src/graphcalc_worksheet/units.rs";
const DESTINATION: &str = "../carbonplot-py/src/unit_catalog.rs";
const TEST_MODULE: &str =
    "#[cfg(test)]\n#[path = \"unit_program_tests.rs\"]\nmod program_tests;\n\n";
const USAGE: &str = "Usage: carbonplot-sync-unit-catalog [--check] <datenburg_root>";

fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn generate(input: &str) -> io::Result<String> {
    let canonical = normalize_line_endings(input);
    if canonical.matches(TEST_MODULE).count() != 1 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Could not identify the Datenburg unit catalog test module.",
        ));
    }
    let digest = Sha256::digest(canonical.as_bytes());
    let body = canonical.replace(TEST_MODULE, "");
    Ok(format!(
        "#![allow(dead_code, clippy::missing_const_for_thread_local)]\n\
         // Generated from the Datenburg worksheet unit catalog.\n\
         // Source SHA-256 (LF): {digest:x}\n{body}"
    ))
}

fn synchronize(source: &Path, destination: &Path, check: bool) -> io::Result<()> {
    let catalog = generate(&fs::read_to_string(source)?)?;
    if check {
        if normalize_line_endings(&fs::read_to_string(destination)?) != catalog {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Embedded CarbonPlot unit catalog is out of sync.",
            ));
        }
        return Ok(());
    }
    fs::write(destination, catalog)
}

fn run() -> io::Result<()> {
    let mut root = None;
    let mut check = false;
    for argument in env::args_os().skip(1) {
        if argument == "--help" || argument == "-h" {
            println!("{USAGE}");
            return Ok(());
        }
        if argument == "--check" {
            check = true;
        } else if argument.to_string_lossy().starts_with('-') || root.is_some() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, USAGE));
        } else {
            root = Some(PathBuf::from(argument));
        }
    }
    let root = root.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, USAGE))?;
    synchronize(
        &root.join(SOURCE),
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(DESTINATION),
        check,
    )
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::FAILURE
        }
    }
}
