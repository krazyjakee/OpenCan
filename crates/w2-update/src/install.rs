//! Replace the running client with an unpacked release.
//!
//! The new files are written beside the old ones first, so a failure leaves
//! the install as it was. The running binary is then swapped by rename:
//! Unix keeps the open file alive, and Windows allows renaming (not deleting)
//! a running .exe, so the old one is left as `.old` and removed next launch.
//! On macOS the whole app bundle is swapped, keeping its signature intact.
//! A Windows Installer (MSI) install is upgraded by its own new MSI instead,
//! and a `.deb` or `.rpm` install by its new package and the package manager.
use crate::Entry;
use crate::package::{self, Package};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const STAGED_APP: &str = ".opencan-update-";
const OLD_APP: &str = ".opencan-old-";

/// What gets replaced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The client binary, with the README and notices beside it.
    Binary(PathBuf),
    /// A macOS app bundle.
    Bundle(PathBuf),
}

/// Whether this install can update itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Install {
    InPlace(Target),
    /// Installed by the Windows MSI: run the new release's MSI over it.
    Installer,
    /// Installed by the release `.deb` or `.rpm`: hand the new package to the
    /// system package manager.
    Package(Package),
    /// Why the player must download the release themselves.
    Manual(String),
}

/// The enclosing `.app` of a macOS client.
pub(crate) fn app_root(exe: &Path) -> Option<&Path> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    exe.ancestors()
        .find(|path| path.extension().is_some_and(|ext| ext == "app"))
}

/// A client run from a Cargo target folder: never replaced by a release.
pub fn developer_build(exe: &Path) -> bool {
    exe.ancestors()
        .skip(1)
        .any(|folder| folder.join("CACHEDIR.TAG").is_file())
}

/// Linux installs a package manager owns.
fn managed(exe: &Path) -> Option<&'static str> {
    if cfg!(target_os = "linux")
        && ["/usr", "/opt", "/nix", "/snap", "/app"]
            .iter()
            .any(|root| exe.starts_with(root))
    {
        return Some("OpenCan was installed from a package, so download the new package");
    }
    None
}

/// The release MSI installs per user into `%LOCALAPPDATA%\Programs\OpenCan`
/// (or legacy `%LOCALAPPDATA%\Programs\Worms2` on earlier installs).
pub(crate) fn msi_install(exe: &Path, local_app_data: Option<&OsStr>) -> bool {
    let (Some(folder), Some(local)) = (exe.parent(), local_app_data) else {
        return false;
    };
    let actual = folder.to_string_lossy().to_lowercase();
    let programs = Path::new(local).join("Programs");
    // Windows paths compare without case.
    ["OpenCan", "Worms2"]
        .iter()
        .any(|name| actual == programs.join(name).to_string_lossy().to_lowercase())
}

fn writable(folder: &Path) -> bool {
    let probe = folder.join(format!(".opencan-write-test-{}", std::process::id()));
    let created = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    let _ = fs::remove_file(&probe);
    created
}

/// Decide how `exe` would be updated, before anything is downloaded.
pub fn plan(exe: &Path) -> Install {
    if let Some(package) = package::owner(exe) {
        return match package::unsupported(package) {
            Some(reason) => Install::Manual(reason),
            None => Install::Package(package),
        };
    }
    if let Some(reason) = managed(exe) {
        return Install::Manual(reason.to_owned());
    }
    if cfg!(windows) && msi_install(exe, std::env::var_os("LOCALAPPDATA").as_deref()) {
        return Install::Installer;
    }
    let target = match app_root(exe) {
        Some(app) => Target::Bundle(app.to_path_buf()),
        None => Target::Binary(exe.to_path_buf()),
    };
    let path = match &target {
        Target::Binary(path) | Target::Bundle(path) => path,
    };
    match path.parent() {
        Some(folder) if writable(folder) => Install::InPlace(target),
        _ => Install::Manual("OpenCan's folder is read-only".to_owned()),
    }
}

fn io(what: &str, path: &Path, error: std::io::Error) -> String {
    format!("Could not {what} {}: {error}", path.display())
}

fn write_file(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let mut file = fs::File::create(path).map_err(|error| io("write", path, error))?;
    file.write_all(data)
        .and_then(|()| file.sync_all())
        .map_err(|error| io("write", path, error))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
            .map_err(|error| io("set permissions on", path, error))?;
    }
    #[cfg(not(unix))]
    let _ = mode;
    Ok(())
}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    fs::rename(from, to).map_err(|error| io("replace", to, error))
}

fn sibling(path: &Path, name: String) -> PathBuf {
    path.with_file_name(name)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Put `entries` in place of `target`.
pub fn install(target: &Target, entries: &[Entry]) -> Result<(), String> {
    match target {
        Target::Binary(exe) => install_binary(exe, entries),
        Target::Bundle(app) => install_bundle(app, entries),
    }
}

fn install_binary(exe: &Path, entries: &[Entry]) -> Result<(), String> {
    let mismatch = || "The download does not match this kind of install.".to_owned();
    let (clients, others): (Vec<_>, Vec<_>) = entries
        .iter()
        .partition(|entry| matches!(entry.path.as_str(), "w2-client" | "w2-client.exe"));
    let [client] = clients.as_slice() else {
        return Err(mismatch());
    };
    if others.iter().any(|entry| entry.path.contains('/')) {
        return Err(mismatch());
    }
    let name = file_name(exe);
    let staged = sibling(exe, format!(".{name}.new"));
    write_file(&staged, &client.data, 0o755)?;
    for entry in others {
        let path = sibling(exe, entry.path.clone());
        let temporary = sibling(exe, format!(".{}.new", entry.path));
        write_file(&temporary, &entry.data, entry.mode)?;
        rename(&temporary, &path)?;
    }
    if cfg!(windows) {
        let old = sibling(exe, format!("{name}.old"));
        let _ = fs::remove_file(&old);
        rename(exe, &old)?;
        if let Err(error) = rename(&staged, exe) {
            let _ = fs::rename(&old, exe);
            return Err(error);
        }
        Ok(())
    } else {
        rename(&staged, exe)
    }
}

fn install_bundle(app: &Path, entries: &[Entry]) -> Result<(), String> {
    let mismatch = || "The download does not match this kind of install.".to_owned();
    let bundle = entries
        .first()
        .and_then(|entry| entry.path.split_once('/'))
        .map(|(bundle, _)| bundle)
        .filter(|bundle| bundle.ends_with(".app"))
        .ok_or_else(mismatch)?;
    let id = std::process::id();
    let staged = sibling(app, format!("{STAGED_APP}{id}.app"));
    let old = sibling(app, format!("{OLD_APP}{id}.app"));
    let _ = fs::remove_dir_all(&staged);
    let _ = fs::remove_dir_all(&old);
    let result = (|| {
        for entry in entries {
            let relative = entry
                .path
                .strip_prefix(bundle)
                .and_then(|path| path.strip_prefix('/'))
                .ok_or_else(mismatch)?;
            let path = staged.join(relative);
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder).map_err(|error| io("create", folder, error))?;
            }
            write_file(&path, &entry.data, entry.mode)?;
        }
        if !staged.join("Contents/MacOS").is_dir() {
            return Err(mismatch());
        }
        rename(app, &old)?;
        if let Err(error) = rename(&staged, app) {
            let _ = fs::rename(&old, app);
            return Err(error);
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staged);
    }
    let _ = fs::remove_dir_all(&old);
    result
}

/// A downloaded MSI or Linux package in the temporary folder.
pub(crate) fn downloaded_installer(name: &str) -> bool {
    name.starts_with(crate::INSTALLER_PREFIX)
        && [".msi", ".deb", ".rpm"]
            .iter()
            .any(|extension| name.ends_with(extension))
}

/// Remove what an earlier update left behind: the old Windows binary, a
/// downloaded installer or package and any staged or replaced app bundle.
pub fn clean_previous(exe: &Path) {
    if let Ok(children) = fs::read_dir(std::env::temp_dir()) {
        for child in children.flatten() {
            let name = child.file_name().to_string_lossy().into_owned();
            if downloaded_installer(&name) {
                let _ = fs::remove_file(child.path());
            }
        }
    }
    let name = file_name(exe);
    let _ = fs::remove_file(sibling(exe, format!("{name}.old")));
    let _ = fs::remove_file(sibling(exe, format!(".{name}.new")));
    let Some(app) = app_root(exe) else {
        return;
    };
    let Some(Ok(children)) = app.parent().map(fs::read_dir) else {
        return;
    };
    for child in children.flatten() {
        let name = child.file_name().to_string_lossy().into_owned();
        if name.starts_with(STAGED_APP) || name.starts_with(OLD_APP) {
            let _ = fs::remove_dir_all(child.path());
        }
    }
}
