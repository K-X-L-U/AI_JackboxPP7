use std::io;

/// Checks the game process before the CLI mutates content.
#[cfg(windows)]
pub fn ensure_game_stopped() -> io::Result<()> {
    use std::path::PathBuf;
    use std::process::Command;

    let system_root = std::env::var_os("SystemRoot").ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "переменная SystemRoot отсутствует")
    })?;
    let output = Command::new(PathBuf::from(system_root).join("System32/tasklist.exe"))
        .args(["/FO", "CSV", "/NH"])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("не удалось получить список процессов"));
    }
    let running = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix('"')?.split_once('"'))
        .any(|(image, _)| image.eq_ignore_ascii_case("The Jackbox Party Pack 7.exe"));
    if running {
        return Err(io::Error::other(
            "закройте The Jackbox Party Pack 7 перед изменением контента",
        ));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn ensure_game_stopped() -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "применение пакета поддерживается в Windows",
    ))
}
