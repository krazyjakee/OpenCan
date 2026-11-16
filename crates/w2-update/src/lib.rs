//! Updates from the project's GitHub releases.
//!
//! The newest release is read from the `releases/latest` redirect, so no
//! API token, JSON or rate-limited endpoint is involved. Its portable archive
//! for this platform is checked against the release's published SHA-256,
//! unpacked in memory and swapped in beside the running client. A Windows
//! Installer install is upgraded by handing the new, checked MSI to the
//! system's msiexec, and a `.deb` or `.rpm` install by handing the new,
//! checked package to the system package manager under `pkexec`; these are
//! the only processes this crate starts. Other installs a package manager
//! owns are never touched; the player is pointed at the release page
//! instead. Otherwise the player restarts.

mod archive;
mod install;
mod msi;
mod net;
mod package;

use std::fmt;
use std::path::{Path, PathBuf};

pub use archive::Entry;
pub use install::{Install, Target, clean_previous, developer_build, install, plan};
pub use msi::run_installer;
pub use package::{Package, install_package};

/// Where releases are published.
pub const REPOSITORY: &str = "krazyjakee/OpenCan";
const ORIGIN: &str = "https://github.com";

/// The largest archive accepted; releases are about 35 MB.
const MAX_ARCHIVE_BYTES: u64 = 256 * 1024 * 1024;
/// Downloaded MSIs and Linux packages wait in the temporary folder under
/// this name.
const INSTALLER_PREFIX: &str = "OpenCan-update-";

/// A release version: major.minor.patch. Pre-releases are never offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// `0.1.3` or `v0.1.3`. A pre-release suffix or anything else is `None`.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.strip_prefix('v').unwrap_or(text);
        let mut parts = text.split('.').map(|part| {
            let canonical = !part.is_empty()
                && part.bytes().all(|byte| byte.is_ascii_digit())
                && (part == "0" || !part.starts_with('0'));
            canonical.then(|| part.parse().ok()).flatten()
        });
        let version = Self {
            major: parts.next()??,
            minor: parts.next()??,
            patch: parts.next()??,
        };
        parts.next().is_none().then_some(version)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// How this platform's portable release is packed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    TarGz,
    Zip,
}

/// The release name and archive format for the platform this was built for.
pub fn platform() -> Option<(&'static str, Format)> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some(("linux-x86_64", Format::TarGz))
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some(("windows-x86_64", Format::Zip))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some(("macos-aarch64", Format::Zip))
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some(("macos-x86_64", Format::Zip))
    } else {
        None
    }
}

/// One release source: GitHub, or a local server in tests.
#[derive(Clone, Debug)]
pub struct Releases {
    origin: String,
    repository: String,
    agent: String,
}

impl Releases {
    /// The project's GitHub releases. `client` names the caller's version.
    pub fn github(client: &str) -> Self {
        Self::new(ORIGIN, REPOSITORY, client)
    }

    pub fn new(origin: &str, repository: &str, client: &str) -> Self {
        Self {
            origin: origin.trim_end_matches('/').to_owned(),
            repository: repository.to_owned(),
            agent: format!("OpenCan/{client}"),
        }
    }

    /// The release's page, for players who download it themselves.
    pub fn page(&self, version: Version) -> String {
        format!(
            "{}/{}/releases/tag/v{version}",
            self.origin, self.repository
        )
    }

    /// The newest published release, or `None` when none can be seen.
    pub fn latest(&self) -> Result<Option<Version>, String> {
        let url = format!("{}/{}/releases/latest", self.origin, self.repository);
        let Some(location) = net::redirect(&url, &self.agent)? else {
            return Ok(None);
        };
        // GitHub sends the newest release's tag page, or the release list
        // when there is none.
        Ok(location
            .rsplit_once("/releases/tag/")
            .and_then(|(_, tag)| Version::parse(tag)))
    }

    /// Download `version`'s archive for this platform, check it against the
    /// published SHA-256 and unpack it. `progress` hears bytes so far and the
    /// expected total.
    pub fn download(
        &self,
        version: Version,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<Entry>, String> {
        let (name, format) = platform().ok_or("No release is built for this platform.")?;
        let extension = match format {
            Format::TarGz => "tar.gz",
            Format::Zip => "zip",
        };
        let bytes = self.fetch(
            version,
            &format!("opencan-{version}-{name}.{extension}"),
            progress,
        )?;
        match format {
            Format::TarGz => archive::tar_gz(&bytes),
            Format::Zip => archive::zip(&bytes),
        }
    }
}

impl Releases {
    /// Download `version`'s Windows MSI, check it and leave it in the
    /// temporary folder for [`run_installer`].
    pub fn download_installer(
        &self,
        version: Version,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, String> {
        let bytes = self.fetch(
            version,
            &format!("opencan-{version}-windows-x86_64.msi"),
            progress,
        )?;
        let path = std::env::temp_dir().join(format!("{INSTALLER_PREFIX}{version}.msi"));
        std::fs::write(&path, bytes)
            .map_err(|error| format!("Could not save the installer: {error}"))?;
        Ok(path)
    }

    /// Download `version`'s `.deb` or `.rpm`, check it and leave it in the
    /// temporary folder for [`install_package`].
    pub fn download_package(
        &self,
        version: Version,
        package: Package,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<PathBuf, String> {
        let bytes = self.fetch(version, &package.asset(version), progress)?;
        let path = std::env::temp_dir().join(format!(
            "{INSTALLER_PREFIX}{version}-{}.{}",
            std::process::id(),
            package.extension()
        ));
        save_private(&path, &bytes)
            .map_err(|error| format!("Could not save the package: {error}"))?;
        Ok(path)
    }

    /// One release file, checked against its published SHA-256.
    fn fetch(
        &self,
        version: Version,
        asset: &str,
        progress: &mut dyn FnMut(u64, Option<u64>),
    ) -> Result<Vec<u8>, String> {
        let url = format!(
            "{}/{}/releases/download/v{version}/{asset}",
            self.origin, self.repository
        );
        let checksum = net::get(&format!("{url}.sha256"), &self.agent, 1024, &mut |_, _| {})?;
        let expected = parse_checksum(&checksum, asset)?;
        let bytes = net::get(&url, &self.agent, MAX_ARCHIVE_BYTES, progress)?;
        if sha256_hex(&bytes) != expected {
            return Err("The download does not match its published checksum.".to_owned());
        }
        Ok(bytes)
    }
}

/// Write a file root will install from a shared temporary folder: a fresh
/// file only this user can change (no existing file or link is followed),
/// which the package manager's unprivileged download user can still read.
fn save_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o644);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// `<hex>  <name>` as written by `sha256sum`.
fn parse_checksum(bytes: &[u8], asset: &str) -> Result<String, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "The checksum file is not text.")?;
    let (hash, name) = text
        .trim_end()
        .split_once("  ")
        .ok_or("The checksum file is malformed.")?;
    if name != asset
        || hash.len() != 64
        || !hash
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("The checksum file does not describe this download.".to_owned());
    }
    Ok(hash.to_owned())
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The running client, as the operating system reports it.
pub fn current_exe() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(|error| format!("Could not find the running client: {error}"))
}

/// The folder an update replaces: the app bundle on macOS, else the client's.
pub fn install_folder(exe: &Path) -> Option<&Path> {
    install::app_root(exe).or_else(|| exe.parent())
}

#[cfg(test)]
mod tests;
