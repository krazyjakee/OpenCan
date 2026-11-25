use super::*;
use crate::install::Target;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

fn temp(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("w2-update-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn tar_gz(files: &[(&str, u32, &[u8])]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (path, mode, data) in files {
        let mut header = [0u8; 512];
        header[..path.len()].copy_from_slice(path.as_bytes());
        header[100..108].copy_from_slice(format!("{mode:07o}\0").as_bytes());
        header[124..136].copy_from_slice(format!("{:011o}\0", data.len()).as_bytes());
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        tar.extend_from_slice(&header);
        tar.extend_from_slice(data);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.extend_from_slice(&[0; 1024]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&tar).unwrap();
    gz.finish().unwrap()
}

fn zip(files: &[(&str, u32, &[u8], bool)]) -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (path, mode, data, deflate) in files {
        let packed = if *deflate {
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(data).unwrap();
            encoder.finish().unwrap()
        } else {
            data.to_vec()
        };
        let method: u16 = if *deflate { 8 } else { 0 };
        let offset = out.len() as u32;
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&[20, 0, 0, 0]);
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&[0; 8]); // time, date, crc
        out.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(path.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&packed);
        directory.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        directory.extend_from_slice(&[20, 3, 20, 0, 0, 0]);
        directory.extend_from_slice(&method.to_le_bytes());
        directory.extend_from_slice(&[0; 8]);
        directory.extend_from_slice(&(packed.len() as u32).to_le_bytes());
        directory.extend_from_slice(&(data.len() as u32).to_le_bytes());
        directory.extend_from_slice(&(path.len() as u16).to_le_bytes());
        directory.extend_from_slice(&[0; 8]); // extra, comment, disk, internal
        directory.extend_from_slice(&((0o100000 | mode) << 16).to_le_bytes());
        directory.extend_from_slice(&offset.to_le_bytes());
        directory.extend_from_slice(path.as_bytes());
    }
    let start = out.len() as u32;
    out.extend_from_slice(&directory);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(directory.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

#[test]
fn versions_parse_and_order() {
    let v = |text| Version::parse(text).unwrap();
    assert_eq!(v("v0.1.3"), v("0.1.3"));
    assert!(v("0.1.10") > v("0.1.9"));
    assert!(v("1.0.0") > v("0.99.99"));
    assert_eq!(v("0.1.3").to_string(), "0.1.3");
    for bad in ["", "0.1", "0.1.3.4", "0.1.3-rc1", "0.01.3", "a.b.c", "0..3"] {
        assert_eq!(Version::parse(bad), None, "{bad}");
    }
}

#[test]
fn checksums_name_their_file() {
    let hash = "3107faf8e75076b4d21ca2e5632690fe8864e3998f1237810ca913b9b7351951";
    let good = format!("{hash}  opencan-0.1.3-linux-x86_64.tar.gz\n");
    assert_eq!(
        parse_checksum(good.as_bytes(), "opencan-0.1.3-linux-x86_64.tar.gz").unwrap(),
        hash
    );
    assert!(parse_checksum(good.as_bytes(), "opencan-0.1.3-windows-x86_64.zip").is_err());
    assert!(parse_checksum(b"nonsense", "x").is_err());
}

#[test]
fn reads_tar_and_zip_releases() {
    let tar = archive::tar_gz(&tar_gz(&[
        ("w2-client", 0o755, b"binary"),
        ("README.md", 0o644, b"readme"),
    ]))
    .unwrap();
    assert_eq!(tar.len(), 2);
    assert_eq!((tar[0].path.as_str(), tar[0].mode), ("w2-client", 0o755));
    assert_eq!(tar[1].data, b"readme");

    let zip = archive::zip(&zip(&[
        (
            "OpenCan.app/Contents/MacOS/w2-client",
            0o755,
            b"binary",
            true,
        ),
        ("OpenCan.app/Contents/Info.plist", 0o644, b"plist", false),
    ]))
    .unwrap();
    assert_eq!(zip[0].path, "OpenCan.app/Contents/MacOS/w2-client");
    assert_eq!(
        (zip[0].mode, zip[0].data.as_slice()),
        (0o755, &b"binary"[..])
    );
    assert_eq!(zip[1].data, b"plist");
}

#[test]
fn refuses_unsafe_archives() {
    for path in ["../evil", "/etc/passwd", "a/../../b", "a\\b"] {
        assert!(
            archive::tar_gz(&tar_gz(&[(path, 0o644, b"x")])).is_err(),
            "{path}"
        );
        assert!(
            archive::zip(&zip(&[(path, 0o644, b"x", false)])).is_err(),
            "{path}"
        );
    }
    assert!(archive::tar_gz(b"not gzip").is_err());
    assert!(archive::zip(b"not a zip").is_err());
}

#[test]
fn replaces_a_binary_and_its_documents() {
    let folder = temp("binary");
    let exe = folder.join("w2-client");
    std::fs::write(&exe, "old").unwrap();
    std::fs::write(folder.join("README.md"), "old readme").unwrap();
    let entries = archive::tar_gz(&tar_gz(&[
        ("w2-client", 0o755, b"new"),
        ("README.md", 0o644, b"new readme"),
    ]))
    .unwrap();
    assert_eq!(plan(&exe), Install::InPlace(Target::Binary(exe.clone())));
    install(&Target::Binary(exe.clone()), &entries).unwrap();
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
    assert_eq!(
        std::fs::read_to_string(folder.join("README.md")).unwrap(),
        "new readme"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&exe).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
    }
    // A bundle archive never lands on a bare binary.
    let bundle = archive::zip(&zip(&[(
        "OpenCan.app/Contents/MacOS/w2-client",
        0o755,
        b"x",
        false,
    )]));
    assert!(install(&Target::Binary(exe.clone()), &bundle.unwrap()).is_err());
    assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new");
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn swaps_a_whole_app_bundle() {
    for installed_name in ["OpenCan.app", "Worms2.app"] {
        let folder = temp(&format!("bundle-{installed_name}"));
        let app = folder.join(installed_name);
        std::fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        std::fs::write(app.join("Contents/MacOS/w2-client"), "old").unwrap();
        std::fs::write(app.join("Contents/obsolete"), "old").unwrap();
        let entries = archive::zip(&zip(&[
            ("OpenCan.app/Contents/Info.plist", 0o644, b"plist", true),
            ("OpenCan.app/Contents/MacOS/w2-client", 0o755, b"new", true),
        ]))
        .unwrap();
        install(&Target::Bundle(app.clone()), &entries).unwrap();
        assert_eq!(
            std::fs::read_to_string(app.join("Contents/MacOS/w2-client")).unwrap(),
            "new"
        );
        assert!(!app.join("Contents/obsolete").exists());
        let leftovers: Vec<_> = std::fs::read_dir(&folder).unwrap().collect();
        assert_eq!(leftovers.len(), 1, "only the app remains");
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[test]
fn developer_builds_are_recognised() {
    let folder = temp("cargo");
    std::fs::create_dir_all(folder.join("debug")).unwrap();
    std::fs::write(folder.join("CACHEDIR.TAG"), "Signature").unwrap();
    assert!(developer_build(&folder.join("debug/w2-client")));
    assert!(!developer_build(&std::env::temp_dir().join("w2-client")));
    std::fs::remove_dir_all(folder).unwrap();
}

/// Serve `routes` (path → status, headers, body) over plain HTTP.
fn serve(routes: Vec<(String, u16, String, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            let path = request.split(' ').nth(1).unwrap_or("").to_owned();
            let (status, headers, body) = routes
                .iter()
                .find(|(route, ..)| *route == path)
                .map(|(_, status, headers, body)| (*status, headers.clone(), body.clone()))
                .unwrap_or((404, String::new(), Vec::new()));
            let head = format!(
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    origin
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn finds_downloads_and_checks_the_latest_release() {
    let archive = tar_gz(&[("w2-client", 0o755, b"new client")]);
    let asset = "opencan-9.9.9-linux-x86_64.tar.gz";
    let download = format!("/o/r/releases/download/v9.9.9/{asset}");
    let checksum = format!("{}  {asset}\n", sha256_hex(&archive));
    let origin = serve(vec![
        (
            "/o/r/releases/latest".to_owned(),
            302,
            "Location: https://github.com/o/r/releases/tag/v9.9.9\r\n".to_owned(),
            Vec::new(),
        ),
        (download.clone(), 200, String::new(), archive.clone()),
        (
            format!("{download}.sha256"),
            200,
            String::new(),
            checksum.into_bytes(),
        ),
    ]);
    let releases = Releases::new(&origin, "o/r", "test");
    let latest = releases.latest().unwrap().unwrap();
    assert_eq!(latest.to_string(), "9.9.9");
    let mut seen = 0;
    let entries = releases
        .download(latest, &mut |done, total| {
            seen = done;
            assert_eq!(total, Some(archive.len() as u64));
        })
        .unwrap();
    assert_eq!(seen, archive.len() as u64);
    assert_eq!(entries[0].data, b"new client");

    // A release whose checksum disagrees is refused.
    let tampered = serve(vec![
        (download.clone(), 200, String::new(), b"tampered".to_vec()),
        (
            format!("{download}.sha256"),
            200,
            String::new(),
            format!("{}  {asset}\n", sha256_hex(&archive)).into_bytes(),
        ),
    ]);
    let error = Releases::new(&tampered, "o/r", "test")
        .download(latest, &mut |_, _| {})
        .unwrap_err();
    assert!(error.contains("checksum"), "{error}");
    // No visible release (a private repository answers 404) is not an error.
    assert_eq!(Releases::new(&tampered, "o/r", "test").latest(), Ok(None));
}

/// Unpack real release archives: `W2_RELEASE_DIR` holding the v0.1.3 files.
#[test]
#[ignore = "needs downloaded release archives in W2_RELEASE_DIR"]
fn reads_published_release_archives() {
    let folder = PathBuf::from(std::env::var("W2_RELEASE_DIR").unwrap());
    for (name, expected) in [
        ("worms2-0.1.3-linux-x86_64.tar.gz", "w2-client"),
        ("worms2-0.1.3-windows-x86_64.zip", "w2-client.exe"),
        (
            "worms2-0.1.3-macos-aarch64.zip",
            "Worms2.app/Contents/MacOS/w2-client",
        ),
    ] {
        let bytes = std::fs::read(folder.join(name)).unwrap();
        let checksum = std::fs::read(folder.join(format!("{name}.sha256"))).unwrap();
        assert_eq!(sha256_hex(&bytes), parse_checksum(&checksum, name).unwrap());
        let entries = if name.ends_with(".zip") {
            archive::zip(&bytes)
        } else {
            archive::tar_gz(&bytes)
        }
        .unwrap();
        let client = entries.iter().find(|entry| entry.path == expected).unwrap();
        assert!(client.data.len() > 1_000_000, "{name}");
        if !name.contains("windows") {
            assert_eq!(client.mode, 0o755, "{name}");
        }
    }
}

/// HTTPS to GitHub through the system's certificates. `W2_UPDATE_REPOSITORY`
/// picks the repository; any public one with releases will do.
#[test]
#[ignore = "needs the internet"]
fn reads_a_public_latest_release_over_https() {
    let repository = std::env::var("W2_UPDATE_REPOSITORY").unwrap_or("rust-lang/rust".into());
    let latest = Releases::new(ORIGIN, &repository, "test").latest().unwrap();
    assert!(
        latest.is_some_and(|version| version.major >= 1),
        "{latest:?}"
    );
}

#[test]
fn recognises_the_per_user_msi_folder() {
    let local = std::ffi::OsString::from("/home/u/AppData/Local");
    let exe = |path: &str| PathBuf::from(path);
    assert!(install::msi_install(
        &exe("/home/u/AppData/Local/Programs/OpenCan/w2-client.exe"),
        Some(&local)
    ));
    assert!(install::msi_install(
        &exe("/home/u/appdata/local/programs/opencan/w2-client.exe"),
        Some(&local)
    ));
    // Legacy Worms2 MSI installs are still recognised for smooth upgrades.
    assert!(install::msi_install(
        &exe("/home/u/AppData/Local/Programs/Worms2/w2-client.exe"),
        Some(&local)
    ));
    // Windows paths ignore case.
    assert!(install::msi_install(
        &exe("/home/u/appdata/local/programs/worms2/w2-client.exe"),
        Some(&local)
    ));
    assert!(!install::msi_install(
        &exe("/home/u/Games/OpenCan/w2-client.exe"),
        Some(&local)
    ));
    assert!(!install::msi_install(
        &exe("/home/u/AppData/Local/Programs/OpenCan/w2-client.exe"),
        None
    ));
}

/// Downloads land in the shared temporary folder, which clean_previous
/// sweeps; tests that download one take turns.
static TEMPORARY_DOWNLOADS: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn downloads_and_checks_the_windows_installer() {
    let _turn = TEMPORARY_DOWNLOADS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let msi = b"pretend msi".to_vec();
    let asset = "opencan-9.9.8-windows-x86_64.msi";
    let download = format!("/o/r/releases/download/v9.9.8/{asset}");
    let checksum = format!("{}  {asset}\n", sha256_hex(&msi));
    let origin = serve(vec![
        (download.clone(), 200, String::new(), msi.clone()),
        (
            format!("{download}.sha256"),
            200,
            String::new(),
            checksum.into_bytes(),
        ),
    ]);
    let version = Version::parse("9.9.8").unwrap();
    let path = Releases::new(&origin, "o/r", "test")
        .download_installer(version, &mut |_, _| {})
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), msi);
    assert!(file_name_starts(&path, INSTALLER_PREFIX));
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some(format!("{INSTALLER_PREFIX}{version}-{}.msi", std::process::id()).as_str())
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o022, 0, "only this user may change it");
    }
    // The next launch clears it away.
    clean_previous(&std::env::temp_dir().join("absent/w2-client"));
    assert!(!path.exists());
}

fn file_name_starts(path: &Path, prefix: &str) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().starts_with(prefix))
}

#[test]
fn names_the_linux_package_assets() {
    let version = Version::parse("1.2.3").unwrap();
    assert_eq!(
        Package::Deb.asset(version),
        "opencan-1.2.3-linux-x86_64.deb"
    );
    assert_eq!(
        Package::Rpm.asset(version),
        "opencan-1.2.3-linux-x86_64.rpm"
    );
}

#[test]
fn recognises_the_package_that_owns_the_client() {
    let exe = Path::new(package::PACKAGED_CLIENT);
    let list = "/.\n/usr\n/usr/bin\n/usr/bin/w2-client\n/usr/share/doc/opencan/README.md\n";
    assert!(package::dpkg_lists(list, exe));
    assert!(!package::dpkg_lists("/usr/bin/w2-client-old\n", exe));
    assert!(package::rpm_names_package("opencan\n"));
    assert!(!package::rpm_names_package("worms2\n"));
    assert!(!package::rpm_names_package(
        "file /usr/bin/w2-client is not owned by any package\n"
    ));
    // Only the packaged path can be package-owned; a portable copy is not.
    let portable = std::env::temp_dir().join("w2-client");
    assert_eq!(package::owner(&portable), None);
    assert!(!matches!(plan(&portable), Install::Package(_)));
}

#[test]
fn installs_packages_through_pkexec_and_the_system_package_manager() {
    let file = Path::new("/tmp/OpenCan-update-1.2.3-7.deb");
    let with = |tools: &'static [&'static str]| {
        move |path: &Path| tools.iter().any(|tool| path == Path::new(tool))
    };
    let args = |command: package::PackageCommand| {
        assert_eq!(command.program, Path::new("/usr/bin/pkexec"));
        command
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let cases: [(Package, &'static [&'static str], &str); 5] = [
        (
            Package::Deb,
            &["/usr/bin/pkexec", "/usr/bin/apt-get", "/usr/bin/dpkg"],
            "/usr/bin/apt-get install --yes --no-remove",
        ),
        (
            Package::Deb,
            &["/usr/bin/pkexec", "/usr/bin/dpkg"],
            "/usr/bin/dpkg --install",
        ),
        (
            Package::Rpm,
            &["/usr/bin/pkexec", "/usr/bin/dnf", "/usr/bin/rpm"],
            "/usr/bin/dnf install --assumeyes",
        ),
        (
            Package::Rpm,
            &["/usr/bin/pkexec", "/usr/bin/zypper", "/bin/rpm"],
            "/usr/bin/zypper --non-interactive install --allow-unsigned-rpm",
        ),
        (
            Package::Rpm,
            &["/usr/bin/pkexec", "/bin/rpm"],
            "/bin/rpm --upgrade",
        ),
    ];
    for (kind, tools, expected) in cases {
        let command = package::command(kind, file, &with(tools)).unwrap();
        assert_eq!(args(command), format!("{expected} {}", file.display()));
    }
    // Without pkexec, or without a tool for the format, nothing runs.
    assert!(package::command(Package::Deb, file, &with(&["/usr/bin/apt-get"])).is_none());
    assert!(
        package::command(
            Package::Rpm,
            file,
            &with(&["/usr/bin/pkexec", "/usr/bin/dpkg"])
        )
        .is_none()
    );
}

#[test]
fn reports_cancelled_and_failed_package_installs() {
    assert_eq!(package::outcome(Some(0), ""), Ok(()));
    let cancelled = package::outcome(Some(126), "").unwrap_err();
    assert!(cancelled.contains("cancelled"), "{cancelled}");
    let refused = package::outcome(Some(127), "").unwrap_err();
    assert!(refused.contains("did not allow"), "{refused}");
    let failed = package::outcome(
        Some(100),
        "Reading package lists...\nE: Could not get lock /var/lib/dpkg/lock-frontend\n\n",
    )
    .unwrap_err();
    assert!(
        failed.ends_with("E: Could not get lock /var/lib/dpkg/lock-frontend."),
        "{failed}"
    );
    assert!(package::outcome(None, "").is_err(), "killed by a signal");
}

#[test]
fn downloads_and_checks_a_linux_package() {
    let _turn = TEMPORARY_DOWNLOADS
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let deb = b"pretend deb".to_vec();
    let version = Version::parse("9.9.7").unwrap();
    let asset = Package::Deb.asset(version);
    let download = format!("/o/r/releases/download/v9.9.7/{asset}");
    let checksum = format!("{}  {asset}\n", sha256_hex(&deb));
    let origin = serve(vec![
        (download.clone(), 200, String::new(), deb.clone()),
        (
            format!("{download}.sha256"),
            200,
            String::new(),
            checksum.into_bytes(),
        ),
        // The RPM's checksum describes a different download.
        (
            format!(
                "/o/r/releases/download/v9.9.7/{}",
                Package::Rpm.asset(version)
            ),
            200,
            String::new(),
            b"tampered".to_vec(),
        ),
        (
            format!(
                "/o/r/releases/download/v9.9.7/{}.sha256",
                Package::Rpm.asset(version)
            ),
            200,
            String::new(),
            format!(
                "{}  {}\n",
                sha256_hex(b"genuine"),
                Package::Rpm.asset(version)
            )
            .into_bytes(),
        ),
    ]);
    let releases = Releases::new(&origin, "o/r", "test");
    let path = releases
        .download_package(version, Package::Deb, &mut |_, _| {})
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), deb);
    assert!(file_name_starts(&path, INSTALLER_PREFIX));
    assert!(path.extension().is_some_and(|extension| extension == "deb"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o022, 0, "only this user may change it");
    }
    assert!(
        releases
            .download_package(version, Package::Rpm, &mut |_, _| {})
            .is_err()
    );
    assert!(!install::downloaded_installer("OpenCan-update-notes.txt"));
    // The next launch clears it away.
    clean_previous(&std::env::temp_dir().join("absent/w2-client"));
    assert!(!path.exists());
}
