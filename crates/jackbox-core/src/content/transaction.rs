use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};

use super::{hash_bytes, is_link, package::allowed_path, Manifest, Package, TreeKind};

const JOURNAL_VERSION: u32 = 1;
const STAGING_SUFFIX: &str = ".jackbox-staging";

pub struct ContentOperation {
    target: PathBuf,
    backup: PathBuf,
    journal_path: PathBuf,
    baseline: Manifest,
    _lock: File,
}

#[derive(Deserialize, Serialize)]
struct Journal {
    version: u32,
    baseline: Manifest,
    files: BTreeMap<String, String>,
    created_directories: BTreeSet<String>,
}

impl ContentOperation {
    pub fn open(
        target: &Path,
        backup: &Path,
        state_root: &Path,
        baseline: Manifest,
    ) -> Result<Self> {
        let target = target
            .canonicalize()
            .with_context(|| target.display().to_string())?;
        let backup = backup
            .canonicalize()
            .with_context(|| backup.display().to_string())?;
        let state_root = state_root.canonicalize()?;
        ensure!(target.is_dir(), "контент должен быть каталогом");
        ensure!(
            independent(&target, &backup)
                && independent(&target, &state_root)
                && independent(&backup, &state_root),
            "контент, бэкап и каталог состояния должны находиться в отдельных деревьях"
        );
        let identity = target
            .to_str()
            .context("неподдерживаемая кодировка пути контента")?;
        #[cfg(windows)]
        let identity = identity.to_lowercase();
        let state = state_root.join(hash_bytes(identity.as_bytes()));
        fs::create_dir_all(&state)?;
        ensure!(
            !is_link(&fs::symlink_metadata(&state)?),
            "каталог состояния является ссылкой"
        );
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(state.join("operation.lock"))?;
        lock.try_lock()
            .context("для этого каталога уже выполняется операция или блокировка недоступна")?;
        verify_backup(&backup, &baseline)?;
        Ok(Self {
            target,
            backup,
            journal_path: state.join("pending.json"),
            baseline,
            _lock: lock,
        })
    }

    pub fn inject(&self, package: &Package) -> Result<()> {
        self.begin(package)?;
        for (path, bytes) in &package.files {
            replace_file(&self.target, path, bytes)?;
        }
        let mut expected = self.baseline.files.clone();
        expected.extend(
            package
                .files
                .iter()
                .map(|(path, bytes)| (path.clone(), hash_bytes(bytes))),
        );
        self.verify_target(&Manifest { files: expected })
    }

    pub fn restore(&self) -> Result<()> {
        let Some(journal) = self.read_journal()? else {
            return self.verify_target(&self.baseline);
        };
        let observed = Manifest::scan(&self.target, TreeKind::Content)?;
        self.check_recoverable(&journal, &observed)?;
        for path in journal.files.keys() {
            remove_file_if_present(&self.target.join(staging_path(path)))?;
            if let Some(expected) = self.baseline.files.get(path) {
                if observed.files.get(path) != Some(expected) {
                    let original =
                        fs::read(self.backup.join(path)).with_context(|| path.clone())?;
                    ensure!(
                        hash_bytes(&original) == *expected,
                        "бэкап изменился: {path}"
                    );
                    replace_file(&self.target, path, &original)?;
                }
            } else {
                remove_file_if_present(&self.target.join(path))?;
            }
        }
        for directory in &journal.created_directories {
            let directory = self.target.join(directory);
            match fs::remove_dir(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error).with_context(|| directory.display().to_string()),
            }
        }
        self.verify_target(&self.baseline)?;
        fs::remove_file(&self.journal_path).context("закрытие журнала восстановления")
    }

    fn begin(&self, package: &Package) -> Result<()> {
        ensure!(
            self.read_journal()?.is_none(),
            "для этого каталога уже открыт журнал, сначала выполните restore"
        );
        self.verify_target(&self.baseline)?;
        let mut created_directories = BTreeSet::new();
        for path in package.files.keys() {
            ensure!(
                !exists(&self.target.join(staging_path(path)))?,
                "путь временного файла уже занят: {path}"
            );
            ensure!(
                exists(&self.target.join(path))? == self.baseline.files.contains_key(path),
                "конфликт пути назначения: {path}"
            );
            if let Some((parent, _)) = path.rsplit_once('/') {
                let directory = self.target.join(parent);
                if exists(&directory)? {
                    ensure!(directory.is_dir(), "путь занят файлом: {parent}");
                } else {
                    ensure!(
                        directory.parent().is_some_and(Path::is_dir),
                        "отсутствует каталог раунда: {parent}"
                    );
                    created_directories.insert(parent.to_owned());
                }
            }
        }
        let journal = Journal {
            version: JOURNAL_VERSION,
            baseline: Manifest {
                files: self.baseline.files.clone(),
            },
            files: package
                .files
                .iter()
                .map(|(path, bytes)| (path.clone(), hash_bytes(bytes)))
                .collect(),
            created_directories,
        };
        let parent = self.journal_path.parent().context("нет каталога журнала")?;
        let temporary = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(temporary.as_file(), &journal)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist_noclobber(&self.journal_path)
            .context("сохранение журнала применения")?;
        Ok(())
    }

    fn read_journal(&self) -> Result<Option<Journal>> {
        let file = match File::open(&self.journal_path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("открытие журнала"),
        };
        let journal: Journal =
            serde_json::from_reader(io::BufReader::new(file)).context("чтение журнала")?;
        ensure!(
            journal.version == JOURNAL_VERSION,
            "неподдерживаемая версия журнала"
        );
        ensure!(
            journal.baseline == self.baseline,
            "эталон не совпадает с журналом применения"
        );
        ensure!(
            !journal.files.is_empty() && journal.files.keys().all(|path| allowed_path(path)),
            "некорректные пути в журнале"
        );
        let parents: BTreeSet<_> = journal
            .files
            .keys()
            .filter_map(|path| path.rsplit_once('/').map(|(parent, _)| parent))
            .collect();
        ensure!(
            journal.created_directories.iter().all(|parent| {
                parents.contains(parent.as_str())
                    && !self
                        .baseline
                        .files
                        .keys()
                        .any(|path| path.starts_with(&format!("{parent}/")))
            }),
            "некорректные каталоги в журнале"
        );
        Ok(Some(journal))
    }

    fn check_recoverable(&self, journal: &Journal, observed: &Manifest) -> Result<()> {
        let staging: BTreeSet<_> = journal
            .files
            .keys()
            .map(|path| staging_path(path))
            .collect();
        let difference = self.baseline.compare(observed);
        if let Some(path) = difference.missing.first() {
            bail!("исходный файл отсутствует: {path}");
        }
        for path in difference.changed.into_iter().chain(difference.unexpected) {
            if !staging.contains(path) {
                ensure!(
                    observed.files.get(path) == journal.files.get(path),
                    "изменение вне операции: {path}"
                );
            }
        }
        Ok(())
    }

    fn verify_target(&self, expected: &Manifest) -> Result<()> {
        let actual = Manifest::scan(&self.target, TreeKind::Content)?;
        ensure!(
            actual == *expected,
            "контент не совпадает с ожидаемым состоянием, выполните verify"
        );
        Ok(())
    }
}

pub fn verify_backup(backup: &Path, baseline: &Manifest) -> Result<()> {
    ensure!(baseline.file_count() > 0, "эталонный манифест пуст");
    ensure!(
        Manifest::scan(backup, TreeKind::Backup)? == *baseline,
        "бэкап не совпадает с эталонным манифестом"
    );
    Ok(())
}

fn independent(left: &Path, right: &Path) -> bool {
    !left.starts_with(right) && !right.starts_with(left)
}

fn staging_path(path: &str) -> String {
    format!("{path}{STAGING_SUFFIX}")
}

fn exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn remove_file_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| path.display().to_string()),
    }
}

fn replace_file(root: &Path, relative: &str, bytes: &[u8]) -> Result<()> {
    let destination = root.join(relative);
    let staging = root.join(staging_path(relative));
    fs::create_dir_all(destination.parent().context("нет родительского каталога")?)?;
    let mut file = File::create_new(&staging).with_context(|| staging.display().to_string())?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(staging, &destination).with_context(|| destination.display().to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLE: &str = "Quiplash3Round1Question.jet";
    const NEW_DIRECTORY: &str = "Quiplash3Round1Question/100000";
    const NEW_FILE: &str = "Quiplash3Round1Question/100000/data.jet";

    struct Fixture {
        _directory: tempfile::TempDir,
        target: PathBuf,
        backup: PathBuf,
        state: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let directory = tempfile::tempdir().unwrap();
            let target = directory.path().join("content");
            let backup = directory.path().join("backup");
            let state = directory.path().join("state");
            fs::create_dir(&state).unwrap();
            for root in [&target, &backup] {
                fs::create_dir_all(root.join("Quiplash3Round1Question")).unwrap();
                fs::write(root.join(BUNDLE), b"original bundle").unwrap();
                fs::write(root.join("manifest.jet"), b"original manifest").unwrap();
            }
            Self {
                _directory: directory,
                target,
                backup,
                state,
            }
        }

        fn open(&self) -> Result<ContentOperation> {
            ContentOperation::open(
                &self.target,
                &self.backup,
                &self.state,
                Manifest::scan(&self.backup, TreeKind::Backup)?,
            )
        }
    }

    fn package() -> Package {
        Package {
            files: BTreeMap::from([
                (BUNDLE.to_owned(), b"modified bundle".to_vec()),
                (NEW_FILE.to_owned(), b"new data".to_vec()),
            ]),
        }
    }

    #[test]
    fn restores_after_interruption_and_removes_added_files_and_directories() {
        let fixture = Fixture::new();
        let package = package();
        {
            let operation = fixture.open().unwrap();
            operation.begin(&package).unwrap();
            replace_file(&fixture.target, BUNDLE, &package.files[BUNDLE]).unwrap();
            replace_file(&fixture.target, NEW_FILE, &package.files[NEW_FILE]).unwrap();
            fs::write(
                fixture.target.join(staging_path(BUNDLE)),
                b"incomplete staging",
            )
            .unwrap();
        }
        let operation = fixture.open().unwrap();
        assert!(operation.inject(&package).is_err());
        operation.restore().unwrap();
        operation.restore().unwrap();
        assert!(!fixture.target.join(NEW_DIRECTORY).exists());
        assert!(!operation.journal_path.exists());
        assert_eq!(
            fs::read(fixture.target.join(BUNDLE)).unwrap(),
            b"original bundle"
        );
    }

    #[test]
    fn restore_preserves_unrelated_changes_and_retains_journal() {
        let fixture = Fixture::new();
        let operation = fixture.open().unwrap();
        operation.inject(&package()).unwrap();
        let unrelated = fixture.target.join("manifest.jet");
        fs::write(&unrelated, b"user change").unwrap();
        assert!(operation.restore().is_err());
        assert!(operation.journal_path.is_file());
        assert_eq!(fs::read(unrelated).unwrap(), b"user change");
        assert_eq!(
            fs::read(fixture.target.join(BUNDLE)).unwrap(),
            b"modified bundle"
        );
    }

    #[test]
    fn prevents_concurrent_operations_for_the_same_content_tree() {
        let fixture = Fixture::new();
        let operation = fixture.open().unwrap();
        assert!(fixture.open().is_err());
        drop(operation);
        assert!(fixture.open().is_ok());
    }
}
