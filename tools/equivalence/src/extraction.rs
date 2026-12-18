use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub struct Extraction {
    source: PathBuf,
    output: PathBuf,
    write: bool,
}

impl Extraction {
    #[allow(dead_code)]
    pub fn from_args(executable: &str) -> io::Result<Self> {
        Self::with_stage(executable, &[]).map(|(extraction, _)| extraction)
    }

    pub fn with_stage(executable: &str, stages: &[&str]) -> io::Result<(Self, Option<String>)> {
        let mut args = env::args_os().skip(1);
        let usage = || {
            let stage = if stages.is_empty() { "" } else { " [STAGE]" };
            io::Error::new(io::ErrorKind::InvalidInput,
            format!("usage: {executable} FROZEN_DATENBURG_SRC CARBONPLOT_ROOT [--check|--write]{stage}"))
        };
        let source = args.next().ok_or_else(usage)?.into();
        let output = args.next().ok_or_else(usage)?.into();
        let mut mode = None;
        let mut stage = None;
        for arg in args {
            match arg.to_str() {
                Some("--check") if mode.is_none() => mode = Some(false),
                Some("--write") if mode.is_none() => mode = Some(true),
                Some(name) if stage.is_none() && stages.contains(&name) => {
                    stage = Some(name.to_owned())
                }
                _ => return Err(usage()),
            }
        }
        Ok((
            Self {
                source,
                output,
                write: mode.unwrap_or(false),
            },
            stage,
        ))
    }

    #[allow(dead_code)]
    pub fn verify_test(&self, name: &str, hash: &str) -> io::Result<()> {
        self.verify_datenburg_path(&format!("tests/{name}"), hash)
    }

    pub fn verify_datenburg_path(&self, path: &str, hash: &str) -> io::Result<()> {
        let root = self
            .source
            .ancestors()
            .nth(3)
            .ok_or_else(|| failure(&self.source, "Datenburg root is missing"))?;
        pinned_bytes(&root.join(path), hash).map(|_| ())
    }

    pub fn part(&self, file: &str, hash: &str, first: usize, last: usize) -> io::Result<String> {
        let path = self.source.join(file);
        let bytes = pinned_bytes(&path, hash)?;
        let source = String::from_utf8(bytes).map_err(io::Error::other)?;
        let lines: Vec<_> = source.lines().collect();
        let slice = lines
            .get(first - 1..last)
            .ok_or_else(|| failure(&path, "source line range is missing"))?;
        Ok(format!(
            "// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/{file}:{first}-{last}\n// Source file SHA-256: {hash}\n{}\n",
            slice.join("\n")
        ))
    }

    #[allow(dead_code)]
    pub fn output(&self, path: &str, content: &str) -> io::Result<()> {
        self.format_output(path, content, false)
    }

    #[allow(dead_code)]
    pub fn output_without_children(&self, path: &str, content: &str) -> io::Result<()> {
        self.format_output(path, content, true)
    }

    fn format_output(&self, path: &str, content: &str, skip_children: bool) -> io::Result<()> {
        let path = self.output.join(path);
        let mut command = Command::new("rustfmt");
        command.args(["--edition", "2021", "--emit", "stdout"]);
        if skip_children {
            command.args(["--config", "skip_children=true"]);
        }
        let mut formatter = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        formatter
            .stdin
            .take()
            .expect("piped stdin")
            .write_all(content.as_bytes())?;
        let formatted = formatter.wait_with_output()?;
        if !formatted.status.success() {
            return Err(failure(&path, &String::from_utf8_lossy(&formatted.stderr)));
        }
        let formatted = String::from_utf8(formatted.stdout)
            .map_err(io::Error::other)?
            .replace("\r\n", "\n");
        if self.write {
            fs::create_dir_all(path.parent().expect("output parent"))?;
            fs::write(path, formatted)?;
        } else if fs::read_to_string(&path)?.replace("\r\n", "\n") != formatted {
            return Err(failure(&path, "extracted source differs"));
        }
        Ok(())
    }
}

fn pinned_bytes(path: &Path, hash: &str) -> io::Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != hash {
        return Err(failure(path, "frozen source SHA-256 differs"));
    }
    Ok(bytes)
}

fn failure(path: &Path, message: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {message}", path.display()),
    )
}
