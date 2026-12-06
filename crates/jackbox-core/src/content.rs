use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

mod package;
mod transaction;

pub use package::Package;
pub use transaction::{verify_backup, ContentOperation};

const BACKUP_METADATA: &str = "BACKUP_MANIFEST.txt";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    Content,
    Backup,
}

#[derive(Debug, Error)]
pub enum ManifestError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("ожидался обычный каталог: {0}")]
    NotDirectory(PathBuf),
    #[error("ссылка или специальный файл в дереве контента: {0}")]
    UnsupportedEntry(PathBuf),
    #[error("имя невозможно записать в манифест: {0}")]
    InvalidName(PathBuf),
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Manifest {
    files: BTreeMap<String, String>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Difference<'a> {
    pub missing: Vec<&'a str>,
    pub unexpected: Vec<&'a str>,
    pub changed: Vec<&'a str>,
}

impl Difference<'_> {
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.unexpected.is_empty() && self.changed.is_empty()
    }
}

impl Manifest {
    pub fn scan(root: &Path, kind: TreeKind) -> Result<Self, ManifestError> {
        let metadata = fs::symlink_metadata(root).map_err(|error| io_error(root, error))?;
        if !metadata.is_dir() || is_link(&metadata) {
            return Err(ManifestError::NotDirectory(root.to_owned()));
        }

        let mut files = BTreeMap::new();
        scan_directory(root, "", kind, &mut files)?;
        Ok(Self { files })
    }

    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    pub fn compare<'a>(&'a self, observed: &'a Self) -> Difference<'a> {
        let mut difference = Difference::default();
        for (path, expected_hash) in &self.files {
            match observed.files.get(path) {
                None => difference.missing.push(path),
                Some(observed_hash) if expected_hash != observed_hash => {
                    difference.changed.push(path);
                }
                Some(_) => {}
            }
        }
        difference.unexpected = observed
            .files
            .keys()
            .filter(|path| !self.files.contains_key(*path))
            .map(String::as_str)
            .collect();
        difference
    }
}

fn scan_directory(
    directory: &Path,
    prefix: &str,
    kind: TreeKind,
    files: &mut BTreeMap<String, String>,
) -> Result<(), ManifestError> {
    let entries = fs::read_dir(directory).map_err(|error| io_error(directory, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| io_error(directory, error))?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| io_error(&path, error))?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .filter(|name| !name.contains('\\'))
            .ok_or_else(|| ManifestError::InvalidName(path.clone()))?;
        let relative_path = if prefix.is_empty() {
            name.to_owned()
        } else {
            format!("{prefix}/{name}")
        };

        if is_link(&metadata) {
            return Err(ManifestError::UnsupportedEntry(path));
        }
        if metadata.is_dir() {
            scan_directory(&path, &relative_path, kind, files)?;
        } else if metadata.is_file() {
            if kind == TreeKind::Backup && relative_path == BACKUP_METADATA {
                continue;
            }
            let mut file = File::open(&path).map_err(|error| io_error(&path, error))?;
            let mut hasher = Sha256::new();
            io::copy(&mut file, &mut hasher).map_err(|error| io_error(&path, error))?;
            files.insert(relative_path, format!("{:x}", hasher.finalize()));
        } else {
            return Err(ManifestError::UnsupportedEntry(path));
        }
    }
    Ok(())
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn io_error(path: &Path, source: io::Error) -> ManifestError {
    ManifestError::Io {
        path: path.to_owned(),
        source,
    }
}

fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_nested_files_as_relative_paths_and_hashes_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let nested = directory.path().join("round");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("data.jet"), b"abc").unwrap();

        let manifest = Manifest::scan(directory.path(), TreeKind::Content).unwrap();
        assert_eq!(manifest.file_count(), 1);
        assert_eq!(
            manifest.files["round/data.jet"],
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn ignores_only_root_backup_metadata_in_backup_mode() {
        let directory = tempfile::tempdir().unwrap();
        let nested = directory.path().join("round");
        fs::create_dir(&nested).unwrap();
        fs::write(directory.path().join(BACKUP_METADATA), b"metadata").unwrap();
        fs::write(nested.join(BACKUP_METADATA), b"content").unwrap();

        let content = Manifest::scan(directory.path(), TreeKind::Content).unwrap();
        let backup = Manifest::scan(directory.path(), TreeKind::Backup).unwrap();
        assert_eq!(content.compare(&backup).missing, [BACKUP_METADATA]);
        assert_eq!(backup.file_count(), 1);
    }

    #[test]
    fn detects_missing_added_and_modified_files_even_when_size_matches() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path();
        fs::write(root.join("changed"), b"a").unwrap();
        fs::write(root.join("missing"), b"x").unwrap();
        let expected = Manifest::scan(root, TreeKind::Content).unwrap();

        fs::write(root.join("changed"), b"b").unwrap();
        fs::remove_file(root.join("missing")).unwrap();
        fs::write(root.join("unexpected"), b"x").unwrap();
        let observed = Manifest::scan(root, TreeKind::Content).unwrap();

        assert!(expected.compare(&expected).is_empty());
        assert_eq!(
            expected.compare(&observed),
            Difference {
                missing: vec!["missing"],
                unexpected: vec!["unexpected"],
                changed: vec!["changed"],
            }
        );
    }
}
