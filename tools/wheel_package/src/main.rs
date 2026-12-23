//! Build a portable, checksum-pinned Windows ABI3 wheel.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    env,
    error::Error,
    ffi::OsString,
    fmt::Write as _,
    fs,
    io::{Cursor, Write as _},
    path::{Path, PathBuf},
    process::Command,
};
use zip::{write::SimpleFileOptions, CompressionMethod, DateTime, ZipWriter};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const USAGE: &str = "Usage: carbonplot-wheel-package --output <directory> [--python <python.exe>]";
const WHEEL_TAG: &str = "cp310-abi3-win_amd64";
const PORTABLE_RUSTFLAGS: &str = "-C target-cpu=x86-64";
const PLATFORM_ERROR: &str = "Build this release with Windows AMD64 CPython >= 3.10";

fn command_output(command: &mut Command) -> Result<String> {
    let output = command.output()?;
    if !output.status.success() {
        return Err(format!(
            "{command:?} exited with {}\n{}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )
        .into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

fn python_info(python: &OsString) -> Result<(PathBuf, String)> {
    let details = command_output(Command::new(python).args([
        "-I",
        "-c",
        "import json, platform, struct, sys; print(json.dumps([sys.executable, platform.python_version(), sys.platform == 'win32' and platform.machine().lower() in ('amd64', 'x86_64') and struct.calcsize('P') == 8 and sys.implementation.name == 'cpython' and sys.version_info >= (3, 10)]))",
    ]))?;
    let (executable, version, supported): (PathBuf, String, bool) = serde_json::from_str(&details)?;
    if !supported {
        return Err(PLATFORM_ERROR.into());
    }
    Ok((executable, version))
}

fn cargo(root: &Path) -> Command {
    let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    command.current_dir(root);
    command
}

fn package_version(root: &Path) -> Result<String> {
    let metadata = command_output(cargo(root).args([
        "metadata",
        "--locked",
        "--no-deps",
        "--format-version",
        "1",
    ]))?;
    let metadata: Value = serde_json::from_str(&metadata)?;
    metadata["packages"]
        .as_array()
        .and_then(|packages| {
            packages
                .iter()
                .find(|package| package["name"] == "carbonplot-py")
        })
        .and_then(|package| package["version"].as_str())
        .map(str::to_owned)
        .ok_or_else(|| "CarbonPlot Python package version is missing".into())
}

fn build_extension(root: &Path, python: &Path) -> Result<Vec<u8>> {
    let mut command = cargo(root);
    command
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            "x86_64-pc-windows-msvc",
            "-p",
            "carbonplot-py",
            "--features",
            "extension-module",
            "--message-format=json",
        ])
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS")
        .env("RUSTFLAGS", PORTABLE_RUSTFLAGS)
        .env("PYO3_PYTHON", python);
    let output = command_output(&mut command)?;
    let library = output
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|message| {
            message["reason"] == "compiler-artifact"
                && message["target"]["name"] == "carbonplot_native"
        })
        .filter_map(|message| {
            let filenames = message["filenames"].as_array()?;
            filenames.iter().filter_map(Value::as_str).find_map(|file| {
                let file = Path::new(file);
                (file.file_name().and_then(|name| name.to_str()) == Some("carbonplot_native.dll"))
                    .then(|| file.to_owned())
            })
        })
        .next_back()
        .ok_or("Cargo did not report carbonplot_native.dll")?;
    let binary = fs::read(library)?;
    let lower = binary.to_ascii_lowercase();
    if !lower.windows(12).any(|window| window == b"python3.dll\0")
        || lower.windows(14).any(|window| window == b"python314.dll\0")
    {
        return Err("Extension does not link the Windows stable Python ABI".into());
    }
    Ok(binary)
}

fn wheel_bytes(version: &str, binary: &[u8], stub: &[u8]) -> Result<Vec<u8>> {
    let info = format!("carbonplot_native-{version}.dist-info");
    let metadata = format!(
        "Metadata-Version: 2.1\nName: carbonplot-native\nVersion: {version}\n\
         Requires-Python: >=3.10\nRequires-Dist: numpy\n\nStandalone CarbonPlot engine.\n"
    );
    let wheel = format!(
        "Wheel-Version: 1.0\nGenerator: carbonplot-package\nRoot-Is-Purelib: false\nTag: {WHEEL_TAG}\n"
    );
    let entries = [
        ("carbonplot_native.pyd".to_owned(), binary),
        ("carbonplot_native.pyi".to_owned(), stub),
        (format!("{info}/METADATA"), metadata.as_bytes()),
        (format!("{info}/WHEEL"), wheel.as_bytes()),
    ];
    let options = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(DateTime::from_date_and_time(2026, 1, 1, 0, 0, 0)?);
    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let mut record = String::new();
    for (name, bytes) in entries {
        archive.start_file(&name, options)?;
        archive.write_all(bytes)?;
        let checksum = URL_SAFE_NO_PAD.encode(Sha256::digest(bytes));
        writeln!(record, "{name},sha256={checksum},{}", bytes.len())?;
    }
    let record_name = format!("{info}/RECORD");
    writeln!(record, "{record_name},,")?;
    archive.start_file(record_name, options)?;
    archive.write_all(record.as_bytes())?;
    Ok(archive.finish()?.into_inner())
}

fn package(root: &Path, output: &Path, python: &OsString) -> Result<PathBuf> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return Err(PLATFORM_ERROR.into());
    }
    let (executable, python_version) = python_info(python)?;
    let version = package_version(root)?;
    let binary = build_extension(root, &executable)?;
    let wheel_name = format!("carbonplot_native-{version}-{WHEEL_TAG}.whl");
    let stub = fs::read(root.join("crates/carbonplot-py/carbonplot_native.pyi"))?;
    let wheel = wheel_bytes(&version, &binary, &stub)?;
    let profile = fs::read(root.join("crates/carbonplot-core/src/presentation.rs"))?;
    let catalog = fs::read_to_string(root.join("crates/carbonplot-core/src/unit_catalog.rs"))?;
    let catalog_digest = catalog
        .lines()
        .find_map(|line| line.strip_prefix("// Source SHA-256 (LF): "))
        .filter(|digest| digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .ok_or("Embedded CarbonPlot unit catalog lacks its source checksum")?;
    let commit = command_output(
        Command::new("git")
            .current_dir(root)
            .args(["rev-parse", "HEAD"]),
    )?;
    let status = command_output(
        Command::new("git")
            .current_dir(root)
            .args(["status", "--porcelain"]),
    )?;
    let manifest = json!({
        "version": version,
        "abi": 1,
        "wheel": wheel_name,
        "sha256": format!("{:x}", Sha256::digest(&wheel)),
        "extension_sha256": format!("{:x}", Sha256::digest(&binary)),
        "presentation_sha256": format!("{:x}", Sha256::digest(&profile)),
        "python_min": [3, 10],
        "python_tag": "cp310-abi3",
        "platform": "win_amd64",
        "built_with_python": python_version,
        "rustflags": PORTABLE_RUSTFLAGS,
        "source_commit": commit.trim(),
        "source_tree_dirty": !status.is_empty(),
        "unit_catalog_source_sha256": catalog_digest,
    });
    fs::create_dir_all(output)?;
    let wheel_path = output.join(wheel_name);
    fs::write(&wheel_path, wheel)?;
    fs::write(output.join("presentation.rs"), profile)?;
    fs::write(
        output.join("manifest.json"),
        format!("{}\n", serde_json::to_string_pretty(&manifest)?),
    )?;
    Ok(wheel_path)
}

fn run() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let mut output = None;
    let mut python = env::var_os("PYO3_PYTHON").unwrap_or_else(|| "python".into());
    while let Some(argument) = args.next() {
        match argument.to_str() {
            Some("--help" | "-h") => {
                println!("{USAGE}");
                return Ok(());
            }
            Some("--output") => output = Some(PathBuf::from(args.next().ok_or(USAGE)?)),
            Some("--python") => python = args.next().ok_or(USAGE)?,
            Some(value) => {
                output = Some(PathBuf::from(value.strip_prefix("--output=").ok_or(USAGE)?));
            }
            None => return Err(USAGE.into()),
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = std::path::absolute(output.ok_or(USAGE)?)?;
    println!("{}", package(&root, &output, &python)?.display());
    Ok(())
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
