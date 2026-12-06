#![forbid(unsafe_code)]

use std::fs::{self, File};
use std::io::{self, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, ExitCode};

use anyhow::{bail, ensure, Context, Result};
use clap::{Args, Parser, Subcommand};
use jackbox_core::content::{verify_backup, ContentOperation, Manifest, Package, TreeKind};
use jackbox_launcher::ensure_game_stopped;

#[derive(Parser)]
#[command(about = "Локальный ИИ-ведущий Quiplash 3")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Снять JSON-манифест относительных путей и SHA-256.
    Manifest {
        /// Корень каталога контента.
        directory: PathBuf,
        /// Каталог является резервной копией с файлом BACKUP_MANIFEST.txt.
        #[arg(long)]
        backup: bool,
    },
    /// Сверить каталог контента с сохранённым JSON-манифестом.
    Verify {
        /// JSON-манифест, созданный командой manifest.
        manifest: PathBuf,
        /// Корень проверяемого каталога контента.
        directory: PathBuf,
        /// Каталог является резервной копией с файлом BACKUP_MANIFEST.txt.
        #[arg(long)]
        backup: bool,
    },
    /// Проверить подготовленный пакет R1/R2.
    Validate {
        package: PathBuf,
        #[command(flatten)]
        reference: Reference,
        #[arg(long)]
        ffmpeg: PathBuf,
    },
    /// Применить пакет к исходному контенту с журналом восстановления.
    Inject {
        package: PathBuf,
        directory: PathBuf,
        #[command(flatten)]
        reference: Reference,
        #[arg(long)]
        ffmpeg: PathBuf,
    },
    /// Восстановить исходный контент по журналу и проверенному бэкапу.
    Restore {
        directory: PathBuf,
        #[command(flatten)]
        reference: Reference,
    },
}

#[derive(Args)]
struct Reference {
    /// Путь к эталонному JSON-манифесту.
    #[arg(long)]
    baseline: PathBuf,
    /// Корень резервной копии контента.
    #[arg(long)]
    backup: PathBuf,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Manifest { directory, backup } => {
            let manifest = Manifest::scan(&directory, tree_kind(backup))?;
            if manifest.file_count() == 0 {
                bail!("каталог контента пуст: {}", directory.display());
            }
            let mut output = io::stdout().lock();
            serde_json::to_writer_pretty(&mut output, &manifest)?;
            writeln!(output)?;
        }
        Command::Verify {
            manifest,
            directory,
            backup,
        } => {
            let expected = read_manifest(&manifest)?;
            let observed = Manifest::scan(&directory, tree_kind(backup))?;
            let difference = expected.compare(&observed);
            if !difference.is_empty() {
                for path in difference.missing {
                    eprintln!("Отсутствует: {path}");
                }
                for path in difference.unexpected {
                    eprintln!("Добавлен: {path}");
                }
                for path in difference.changed {
                    eprintln!("Изменён: {path}");
                }
                bail!("контент не совпадает с манифестом: {}", directory.display());
            }
            println!("SHA-256 совпадает для {} файлов", observed.file_count());
        }
        Command::Validate {
            package,
            reference,
            ffmpeg,
        } => {
            let baseline = read_manifest(&reference.baseline)?;
            verify_backup(&reference.backup, &baseline)?;
            let package = load_package(&package, &reference.backup, &ffmpeg)?;
            println!("Пакет проверен, файлов: {}", package.file_count());
        }
        Command::Inject {
            package,
            directory,
            reference,
            ffmpeg,
        } => {
            let baseline = read_manifest(&reference.baseline)?;
            let operation = open_operation(&directory, &reference.backup, baseline)?;
            let package = load_package(&package, &reference.backup, &ffmpeg)?;
            ensure_game_stopped()?;
            operation
                .inject(&package)
                .context("применение пакета; при открытом журнале выполните restore")?;
            println!(
                "Пакет применён, файлов: {}. Для возврата исходного контента выполните restore.",
                package.file_count()
            );
        }
        Command::Restore {
            directory,
            reference,
        } => {
            ensure_game_stopped()?;
            let baseline = read_manifest(&reference.baseline)?;
            let operation = open_operation(&directory, &reference.backup, baseline)?;
            ensure_game_stopped()?;
            operation.restore()?;
            println!("Проверено полное совпадение исходного контента по SHA-256");
        }
    }
    Ok(())
}

fn read_manifest(path: &Path) -> Result<Manifest> {
    let label = path.display();
    let input = File::open(path).with_context(|| format!("открытие {label}"))?;
    let manifest: Manifest = serde_json::from_reader(BufReader::new(input))
        .with_context(|| format!("чтение манифеста {label}"))?;
    ensure!(manifest.file_count() > 0, "манифест пуст: {label}");
    Ok(manifest)
}

fn open_operation(directory: &Path, backup: &Path, baseline: Manifest) -> Result<ContentOperation> {
    let local_data =
        std::env::var_os("LOCALAPPDATA").context("переменная LOCALAPPDATA отсутствует")?;
    let state = PathBuf::from(local_data).join("ai-jackbox/content-transactions");
    fs::create_dir_all(&state)?;
    ContentOperation::open(directory, backup, &state, baseline)
}

fn load_package(directory: &Path, backup: &Path, ffmpeg: &Path) -> Result<Package> {
    let ffmpeg = ffmpeg
        .canonicalize()
        .with_context(|| ffmpeg.display().to_string())?;
    ensure!(ffmpeg.is_file(), "ожидался путь к ffmpeg");
    Package::load(directory, backup, |bytes| {
        let mut audio = tempfile::NamedTempFile::new()?;
        audio.write_all(bytes)?;
        audio.flush()?;
        let result = ProcessCommand::new(&ffmpeg)
            .args([
                "-hide_banner",
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-abort_on",
                "empty_output",
                "-protocol_whitelist",
                "file",
                "-f",
                "ogg",
                "-c:a",
                "vorbis",
                "-i",
            ])
            .arg(audio.path())
            .args(["-map", "0:a:0", "-f", "null", "-"])
            .output()
            .context("запуск ffmpeg")?;
        ensure!(
            result.status.success(),
            "не удалось декодировать Vorbis: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        );
        Ok(())
    })
}

fn tree_kind(backup: bool) -> TreeKind {
    if backup {
        TreeKind::Backup
    } else {
        TreeKind::Content
    }
}
