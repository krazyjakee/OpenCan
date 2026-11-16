//! The only processes the client starts, all to install a release the updater
//! downloaded and checked against its published SHA-256: Windows Installer
//! for an MSI install, and for a `.deb`/`.rpm` install the system package
//! manager under `pkexec` (plus `rpm` asking which package owns the client).
//! The release MSI declares a major upgrade, so it replaces the per-user
//! install in place and Windows' installed-programs record stays right.
use crate::package::PackageCommand;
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

/// Run a package manager command built by [`crate::package::command`] and
/// wait for it. Standard input is closed, so nothing can wait on a terminal.
/// Returns the exit code and what it wrote to standard error.
pub(crate) fn run_package_manager(
    command: &PackageCommand,
) -> Result<(Option<i32>, String), String> {
    std::process::Command::new(&command.program)
        .args(&command.args)
        .output()
        .map(|output| {
            (
                output.status.code(),
                String::from_utf8_lossy(&output.stderr).into_owned(),
            )
        })
        .map_err(|error| {
            format!(
                "Could not start {}: {error}",
                command.program.to_string_lossy()
            )
        })
}

/// The name of the RPM package owning `file`, as `rpm` prints it, or `None`
/// when rpm fails or no package owns it.
pub(crate) fn rpm_owner(rpm: &Path, file: &Path) -> Option<String> {
    let output = std::process::Command::new(rpm)
        .args(["--query", "--queryformat", "%{NAME}\\n", "--file"])
        .arg(file)
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
