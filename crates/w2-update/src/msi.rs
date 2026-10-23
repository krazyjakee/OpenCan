//! The one process the client starts: Windows Installer, given an MSI the
//! updater downloaded and checked against its published SHA-256. The release
//! MSI declares a major upgrade, so it replaces the per-user install in place
//! and Windows' installed-programs record stays right.
use std::path::Path;

/// Start msiexec with a progress bar and no restart, then return at once:
/// the client should quit so its files are free to replace.
#[cfg(windows)]
pub fn run_installer(msi: &Path) -> Result<(), String> {
    use std::process::Command;
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    Command::new(Path::new(&windows).join("System32").join("msiexec.exe"))
        .arg("/i")
        .arg(msi)
        .args(["/passive", "/norestart"])
        .spawn()
        .map(drop)
        .map_err(|error| format!("Could not start the Windows installer: {error}"))
}

#[cfg(not(windows))]
pub fn run_installer(_msi: &Path) -> Result<(), String> {
    Err("Only the Windows release updates through an installer.".to_owned())
}
