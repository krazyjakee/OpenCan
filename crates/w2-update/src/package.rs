//! Linux installs owned by the release `.deb` or `.rpm` package.
//!
//! These are upgraded by the system's own package manager, given the new
//! release's package after it has been checked against its published SHA-256.
//! The package manager keeps owning the files, and nothing outside the
//! package (settings, teams, progress) is touched. `pkexec` asks the player
//! for authorisation; cancelling it, or any failure before the package
//! manager unpacks, leaves the installed package as it was.
use crate::Version;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Where both release packages install the client.
pub(crate) const PACKAGED_CLIENT: &str = "/usr/bin/w2-client";
/// The package name in both formats (`tools/reference/package_installers.py`).
const PACKAGE: &str = "opencan";
/// dpkg's per-package file lists; an amd64 package may carry its architecture.
const DPKG_LISTS: [&str; 2] = [
    "/var/lib/dpkg/info/opencan.list",
    "/var/lib/dpkg/info/opencan:amd64.list",
];
/// Only system folders are searched, never `PATH`, for tools run as root.
const SYSTEM_BINARIES: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];

/// The kind of package that owns this install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Deb,
    Rpm,
}

impl Package {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Deb => "deb",
            Self::Rpm => "rpm",
        }
    }

    /// The release file, as named by the release workflow.
    pub fn asset(self, version: Version) -> String {
        format!("opencan-{version}-linux-x86_64.{}", self.extension())
    }
}

/// A package manager run under `pkexec`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageCommand {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<OsString>,
}

/// Whether a dpkg file list names `exe`.
pub(crate) fn dpkg_lists(list: &str, exe: &Path) -> bool {
    list.lines().any(|line| Path::new(line) == exe)
}

/// Whether `rpm -q --qf '%{NAME}\n' -f <file>` printed this package.
pub(crate) fn rpm_names_package(stdout: &str) -> bool {
    stdout.lines().any(|line| line.trim() == PACKAGE)
}

fn find(name: &str, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    SYSTEM_BINARIES
        .iter()
        .map(|folder| Path::new(folder).join(name))
        .find(|path| exists(path))
}

/// Which release package installed `exe`, if one did.
pub(crate) fn owner(exe: &Path) -> Option<Package> {
    if !cfg!(all(target_os = "linux", target_arch = "x86_64")) || exe != Path::new(PACKAGED_CLIENT)
    {
        return None;
    }
    let dpkg = DPKG_LISTS
        .iter()
        .any(|list| std::fs::read_to_string(list).is_ok_and(|text| dpkg_lists(&text, exe)));
    if dpkg {
        return Some(Package::Deb);
    }
    let rpm = find("rpm", &|path| path.is_file())?;
    crate::msi::rpm_owner(&rpm, exe)
        .is_some_and(|stdout| rpm_names_package(&stdout))
        .then_some(Package::Rpm)
}

/// How `file` would be installed: the distribution's resolver when present,
/// so a new dependency is pulled in, else the bare package tool. `None`
/// without `pkexec` or any tool for the format.
pub(crate) fn command(
    package: Package,
    file: &Path,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PackageCommand> {
    let pkexec = find("pkexec", exists)?;
    let tool =
        |name: &str, args: &[&'static str]| find(name, exists).map(|path| (path, args.to_vec()));
    let (program, options) = match package {
        // --no-remove: apt aborts rather than remove any other package.
        Package::Deb => tool("apt-get", &["install", "--yes", "--no-remove"])
            .or_else(|| tool("dpkg", &["--install"])),
        // The release RPM is unsigned; dnf does not check local packages by
        // default, zypper must be told to accept one.
        Package::Rpm => tool("dnf", &["install", "--assumeyes"])
            .or_else(|| {
                tool(
                    "zypper",
                    &["--non-interactive", "install", "--allow-unsigned-rpm"],
                )
            })
            .or_else(|| tool("rpm", &["--upgrade"])),
    }?;
    let mut args = vec![program.into_os_string()];
    args.extend(options.into_iter().map(OsString::from));
    args.push(file.as_os_str().to_owned());
    Some(PackageCommand {
        program: pkexec,
        args,
    })
}

/// Read `pkexec`'s exit status: 126 is a dismissed password prompt, 127 a
/// refusal or no prompt at all; anything else is the package manager's own.
pub(crate) fn outcome(code: Option<i32>, stderr: &str) -> Result<(), String> {
    match code {
        Some(0) => Ok(()),
        Some(126) => Err("The password prompt was cancelled, so nothing was installed.".to_owned()),
        Some(127) => Err(
            "The system did not allow the install: the password was refused or no password prompt could be shown."
                .to_owned(),
        ),
        _ => {
            let reason = stderr
                .lines()
                .map(str::trim)
                .rfind(|line| !line.is_empty())
                .unwrap_or("it stopped without saying why");
            let reason: String = reason.chars().take(200).collect();
            Err(format!("The package manager could not install the update: {reason}."))
        }
    }
}

/// Install the checked package at `file` with the system package manager,
/// waiting until it finishes. The running client keeps its old binary open;
/// the player restarts to use the new one.
pub fn install_package(package: Package, file: &Path) -> Result<(), String> {
    let command = command(package, file, &|path| path.is_file())
        .ok_or("No system package tool with pkexec was found.")?;
    let (code, stderr) = crate::msi::run_package_manager(&command)?;
    outcome(code, &stderr)
}

/// The reason a package install cannot update itself on this system.
pub(crate) fn unsupported(package: Package) -> Option<String> {
    command(package, Path::new("/"), &|path| path.is_file())
        .is_none()
        .then(|| {
            format!(
                "OpenCan was installed from a .{} package, but this system lacks pkexec or a package tool to install the new one, so download the new package",
                package.extension()
            )
        })
}
