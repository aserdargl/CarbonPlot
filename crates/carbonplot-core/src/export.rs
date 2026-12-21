//! Atomic staged file export and workbook output filename/format helpers.
//!
//! Stages writes beside the destination, updates JPEG JFIF DPI when requested, and resolves export targets.
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const JFIF_HEADER: &[u8] = b"\xff\xe0\x00\x10JFIF\x00";

/// An export owns its staging directory until the encoder and publication finish.
pub struct StagedExport {
    destination: PathBuf,
    directory: PathBuf,
    output: PathBuf,
    permissions: Option<fs::Permissions>,
}

impl StagedExport {
    pub fn new(destination: PathBuf) -> io::Result<Self> {
        Self::create(std::path::absolute(destination)?, None)
    }

    pub fn for_svg(destination: PathBuf) -> io::Result<Self> {
        let (destination, permissions) = svg_destination(std::path::absolute(destination)?)?;
        Self::create(destination, permissions)
    }

    fn create(destination: PathBuf, permissions: Option<fs::Permissions>) -> io::Result<Self> {
        let name = destination.file_name().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Export destination has no file name",
            )
        })?;
        let parent = destination.parent().expect("file name has a parent path");
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let builder = {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = builder;
            builder.mode(0o700);
            builder
        };
        loop {
            let directory = parent.join(format!(
                ".carbonplot-{}",
                crate::coordinates::new_identity()
            ));
            match builder.create(&directory) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                result => result?,
            }
            let output = directory.join(name);
            return Ok(Self {
                destination,
                directory,
                output,
                permissions,
            });
        }
    }

    pub fn output(&self) -> &Path {
        &self.output
    }

    pub fn finish(self, dpi: Option<i64>) -> io::Result<()> {
        if let Some(permissions) = &self.permissions {
            fs::set_permissions(&self.output, permissions.clone())?;
        }
        publish(&self.destination, &self.output, dpi)
    }
}

fn svg_destination(mut path: PathBuf) -> io::Result<(PathBuf, Option<fs::Permissions>)> {
    // Like QSaveFile, replace the referenced file when the destination is a symbolic link.
    for _ in 0..40 {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok((path, None)),
            Err(error) => return Err(error),
        };
        if metadata.is_symlink() {
            let target = fs::read_link(&path)?;
            path = path.parent().unwrap_or(Path::new("")).join(target);
            continue;
        }
        let permissions = metadata.permissions();
        if !metadata.is_file() || permissions.readonly() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Existing export is not writable: {}", path.display()),
            ));
        }
        OpenOptions::new().write(true).open(&path)?;
        return Ok((path, Some(permissions)));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "Too many SVG destination links",
    ))
}

impl Drop for StagedExport {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

pub fn workbook_stem(banner: &str) -> String {
    let mut result = String::new();
    let mut in_separator = false;
    for ch in banner.to_lowercase().chars() {
        let separator = ch.is_whitespace()
            || ('\u{001c}'..='\u{001f}').contains(&ch)
            || matches!(
                ch,
                '.' | '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'
            );
        if !separator {
            result.push(ch);
        } else if !in_separator {
            result.push('_');
        }
        in_separator = separator;
    }
    let result = result.trim_matches('_');
    if result.is_empty() {
        "carbon_plot".into()
    } else {
        result.into()
    }
}

pub fn workbook_target<'a>(
    suffix: &str,
    selected: &str,
    formats: &'a [(String, String, Vec<String>)],
) -> Option<(&'a str, Option<&'a str>)> {
    if suffix.is_empty() {
        let (format, extension, _) = formats.iter().find(|(format, _, _)| format == selected)?;
        return Some((format, Some(extension)));
    }
    let suffix = suffix.to_lowercase();
    formats
        .iter()
        .find(|(_, _, aliases)| aliases.contains(&suffix))
        .map(|(format, _, _)| (format.as_str(), None))
}

/// Publish a completed workbook export staged beside its destination.
pub fn publish(destination: &Path, staged: &Path, dpi: Option<i64>) -> io::Result<()> {
    if let Some(dpi) = dpi {
        let mut file = OpenOptions::new().read(true).write(true).open(staged)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        if let Some(marker) = bytes
            .windows(JFIF_HEADER.len())
            .position(|window| window == JFIF_HEADER)
        {
            let start = marker + 11;
            if bytes.get(start..start + 5).is_none() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Truncated JPEG density field",
                ));
            }
            let [high, low] = (dpi.clamp(1, 65_535) as u16).to_be_bytes();
            file.seek(SeekFrom::Start(start as u64))?;
            // Unit 1 is dots per inch; store the same X and Y density.
            file.write_all(&[1, high, low, high, low])?;
        }
    }
    fs::rename(staged, destination)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staged_export_cleans_companions_on_success_and_failure() {
        let directory = std::env::temp_dir().join(crate::coordinates::new_identity());
        fs::create_dir(&directory).unwrap();
        let destination = directory.join("graph.emf");
        fs::write(&destination, b"original").unwrap();

        for finish in [false, true] {
            let stage = StagedExport::new(destination.clone()).unwrap();
            let stage_directory = stage.output().parent().unwrap().to_owned();
            assert_eq!(stage_directory.parent(), Some(directory.as_path()));
            fs::write(stage.output(), b"new image").unwrap();
            fs::write(stage.output().with_extension("svg"), b"intermediate").unwrap();
            if finish {
                stage.finish(None).unwrap();
                assert_eq!(fs::read(&destination).unwrap(), b"new image");
            } else {
                drop(stage);
                assert_eq!(fs::read(&destination).unwrap(), b"original");
            }
            assert!(!stage_directory.exists());
        }
        fs::remove_file(destination).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn svg_stage_rejects_read_only_destination_before_rendering() {
        let directory = std::env::temp_dir().join(crate::coordinates::new_identity());
        fs::create_dir(&directory).unwrap();
        let destination = directory.join("drawing.svg");
        fs::write(&destination, b"original").unwrap();
        let original_permissions = fs::metadata(&destination).unwrap().permissions();
        let mut read_only = original_permissions.clone();
        read_only.set_readonly(true);
        fs::set_permissions(&destination, read_only).unwrap();
        let error = StagedExport::for_svg(destination.clone()).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(fs::read(&destination).unwrap(), b"original");
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::set_permissions(&destination, original_permissions).unwrap();
        fs::remove_file(destination).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn svg_stage_preserves_referent_permissions() {
        use std::os::unix::fs::{symlink, PermissionsExt};

        let directory = std::env::temp_dir().join(crate::coordinates::new_identity());
        fs::create_dir(&directory).unwrap();
        let destination = directory.join("drawing.svg");
        let alias = directory.join("alias.svg");
        fs::write(&destination, b"original").unwrap();
        fs::set_permissions(&destination, fs::Permissions::from_mode(0o640)).unwrap();
        symlink("drawing.svg", &alias).unwrap();

        let stage = StagedExport::for_svg(alias.clone()).unwrap();
        fs::write(stage.output(), b"svg").unwrap();
        stage.finish(None).unwrap();
        assert!(fs::symlink_metadata(&alias).unwrap().is_symlink());
        assert_eq!(fs::read(&alias).unwrap(), b"svg");
        assert_eq!(
            fs::metadata(&destination).unwrap().permissions().mode() & 0o777,
            0o640
        );
        fs::remove_file(alias).unwrap();
        fs::remove_file(destination).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[test]
    fn workbook_target_respects_explicit_suffixes_and_platform_formats() {
        let formats = [
            ("PNG".into(), "png".into(), vec![".png".into()]),
            (
                "JPEG".into(),
                "jpg".into(),
                vec![".jpg".into(), ".jpeg".into()],
            ),
        ];
        assert_eq!(workbook_stem("  Δ ΟΣ : x?* / Y "), "δ_ος_x_y");
        assert_eq!(workbook_stem(" _ : ?\u{001c} "), "carbon_plot");
        assert_eq!(
            workbook_target("", "JPEG", &formats),
            Some(("JPEG", Some("jpg")))
        );
        assert_eq!(
            workbook_target(".JpEg", "PNG", &formats),
            Some(("JPEG", None))
        );
        assert_eq!(workbook_target(".emf", "PNG", &formats), None);
        assert_eq!(workbook_target(".", "PNG", &formats), None);
    }

    #[test]
    fn export_updates_only_jpeg_density_before_replacing_destination() {
        let directory = std::env::temp_dir().join(crate::coordinates::new_identity());
        fs::create_dir(&directory).unwrap();
        let destination = directory.join("existing.jpg");
        let staged = directory.join("new.jpg");
        fs::write(&destination, b"existing").unwrap();
        fs::write(&staged, JFIF_HEADER).unwrap();
        assert_eq!(
            publish(&destination, &staged, Some(300))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(fs::read(&destination).unwrap(), b"existing");
        let jpeg = [
            b"\xff\xd8".as_slice(),
            JFIF_HEADER,
            &[1, 2, 0, 0, 96, 0, 96, 0, 0, 255, 217],
        ]
        .concat();
        fs::write(&staged, &jpeg).unwrap();
        publish(&destination, &staged, Some(300)).unwrap();
        let mut expected = jpeg;
        expected[13..18].copy_from_slice(&[1, 1, 44, 1, 44]);
        assert_eq!(fs::read(&destination).unwrap(), expected);
        assert!(!staged.exists());
        fs::remove_file(destination).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
