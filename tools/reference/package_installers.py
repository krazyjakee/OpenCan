#!/usr/bin/env python3
"""Build native installers from one checked release archive and its provenance.

The archive must match its provenance digest and pass inspection again first.
Each installer then carries exactly the archive's client, README.md and
THIRD_PARTY_NOTICES.md plus the generated metadata listed in
docs/RELEASE_ALLOWLIST.md. Nothing here builds or executes the client.
"""
import argparse
import hashlib
import json
import os
import pathlib
import re
import shutil
import subprocess
import tarfile
import tempfile
import uuid
import xml.etree.ElementTree as ET
import zipfile

import icon_gen
import release_inspect
import release_policy

FORMATS = {"deb": "linux", "rpm": "linux", "msi": "windows", "dmg": "macos"}
PACKAGE = "opencan"
# Releases up to 0.1.5 shipped the Linux packages under this name.
FORMER_PACKAGE = "worms2"
TITLE = "OpenCan"
MAINTAINER = "Jake Cattrall <krazyjakee@gmail.com>"
SUMMARY = "A modern port of Worms 2 (1997)"
DESCRIPTION = ("One desktop client covers the frontend, hotseat and computer matches,\n"
               "missions, editors, action replay and networked play. It reads the original\n"
               "game data from your own installation and ships none of it.")
# The project is MIT; THIRD_PARTY_NOTICES.md covers the bundled dependencies.
RPM_LICENSE = "MIT"
NOTICES = release_policy.NOTICES_NAME
DESKTOP_ENTRY = f"""[Desktop Entry]
Type=Application
Name={TITLE}
Comment=Play Worms 2 with your own original game data
Exec=w2-client
Icon={PACKAGE}
StartupWMClass={PACKAGE}
Terminal=false
Categories=Game;StrategyGame;
Keywords=worms;artillery;strategy;
"""
LINUX_FILES = {
    "usr/bin/w2-client": "w2-client",
    f"usr/share/doc/{PACKAGE}/README.md": "README.md",
    f"usr/share/doc/{PACKAGE}/{NOTICES}": NOTICES,
}
LINUX_DESKTOP = f"usr/share/applications/{PACKAGE}.desktop"
LINUX_ICON = f"usr/share/icons/hicolor/scalable/apps/{PACKAGE}.svg"
# Every shared library the Linux client links must map to reviewed packages.
GLIBC_LIBRARIES = {"libc.so.6", "libm.so.6", "libpthread.so.0", "libdl.so.2", "librt.so.1",
                   "ld-linux-x86-64.so.2"}
DEB_LIBRARIES = {"libgcc_s.so.1": "libgcc-s1", "libasound.so.2": "libasound2 | libasound2t64",
                 "libudev.so.1": "libudev1"}
WINDOWS_FILES = ("w2-client.exe", "README.md", NOTICES)
WINDOWS_KEY = "Software\\OpenCan"
WINDOWS_ICON_ID = "OpenCanIcon.ico"
WINDOWS_NAMESPACE = uuid.uuid5(uuid.NAMESPACE_DNS, "io.github.worms2.w2-client.windows.x64")
WIX = "http://schemas.microsoft.com/wix/2006/wi"


def _digest(path):
    with pathlib.Path(path).open("rb") as handle:
        return hashlib.file_digest(handle, "sha256").hexdigest()


def write_checksum(path):
    """Write `<file>.sha256` in the format `sha256sum -c` reads."""
    path = pathlib.Path(path)
    checksum = path.with_name(path.name + ".sha256")
    checksum.write_text(f"{_digest(path)}  {path.name}\n", encoding="utf-8", newline="\n")
    return checksum


def profile(platform, signing=None):
    if platform == "macos":
        return "client-macos-app-signed" if signing else "client-macos-app"
    return f"client-{platform}"


def stem(archive):
    return archive.name.removesuffix(".tar.gz").removesuffix(".zip")


def load(provenance_path, root=release_policy.REPO):
    """Return provenance, archive and inspection after binding all three together."""
    provenance_path = pathlib.Path(provenance_path).resolve()
    provenance = json.loads(provenance_path.read_text())
    version = provenance.get("release_version")
    if not version or release_policy.RELEASE_VERSION.fullmatch(version) is None:
        raise ValueError("Installers need a provenance release_version")
    name = provenance["archive"]["path"]
    if pathlib.PurePath(name).name != name:
        raise ValueError("Provenance archive path must be a bare file name")
    archive = provenance_path.parent / name
    if _digest(archive) != provenance["archive"]["sha256"]:
        raise ValueError("Archive differs from its provenance digest")
    inspected = release_inspect.inspect(archive, profile(provenance["platform"], provenance.get("signing")), root=root)
    rows = [{k: row[k] for k in ("path", "bytes", "sha256")} for row in inspected["files"]]
    if rows != provenance["archive"]["members"]:
        raise ValueError("Archive members differ from their provenance")
    return provenance, archive, inspected


def extract(archive, files, destination):
    """Write only the inspected members, re-checking each digest."""
    destination = pathlib.Path(destination)
    with (zipfile.ZipFile(archive) if zipfile.is_zipfile(archive) else tarfile.open(archive)) as handle:
        for row in files:
            if isinstance(handle, zipfile.ZipFile):
                data = handle.read(row["path"])
            else:
                with handle.extractfile(row["path"]) as member:
                    data = member.read()
            if hashlib.sha256(data).hexdigest() != row["sha256"]:
                raise ValueError(f"Archive member changed after inspection: {row['path']}")
            path = destination / row["path"]
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(0o755 if path.name in release_policy.CLIENT_NAMES else 0o644)
    return destination


def deb_version(version):
    base, _, pre = version.partition("-")
    return f"{base}~{pre}" if pre else base


def rpm_version(version):
    base, _, pre = version.partition("-")
    return base, f"0.1.{pre}" if pre else "1"


def needed_libraries(readelf_dynamic):
    return re.findall(r"\(NEEDED\)\s+Shared library: \[([^\]]+)\]", readelf_dynamic)


def deb_depends(needed, glibc_floor):
    depends = [f"libc6 (>= {glibc_floor})"]
    for library in needed:
        if library in GLIBC_LIBRARIES:
            continue
        if library not in DEB_LIBRARIES:
            raise ValueError(f"Unreviewed shared library dependency: {library}")
        depends.append(DEB_LIBRARIES[library])
    return ", ".join(dict.fromkeys(depends))


def rpm_requires(needed, glibc_floor):
    for library in needed:
        if library not in GLIBC_LIBRARIES and library not in DEB_LIBRARIES:
            raise ValueError(f"Unreviewed shared library dependency: {library}")
    return [f"libc.so.6(GLIBC_{glibc_floor})(64bit)"] + [f"{library}()(64bit)" for library in needed]


def linux_dependencies(client):
    """Read DT_NEEDED and the GLIBC symbol-version floor from the client."""
    import linux_sysroot
    dynamic = subprocess.check_output(["readelf", "--dynamic", "--wide", str(client)], text=True)
    return needed_libraries(dynamic), linux_sysroot.check_abi(client, "999")


def linux_payload(stage, root=release_policy.REPO):
    """Installed path -> bytes: the archive's three files plus desktop metadata."""
    payload = {path: (pathlib.Path(stage) / name).read_bytes() for path, name in LINUX_FILES.items()}
    payload[LINUX_DESKTOP] = DESKTOP_ENTRY.encode()
    payload[LINUX_ICON] = icon_gen.svg_bytes(root)
    return payload


def write_tree(payload, root, epoch):
    for name, data in payload.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        path.chmod(0o755 if name.startswith("usr/bin/") else 0o644)
    for path in [*root.rglob("*"), root]:
        if path.is_dir():
            path.chmod(0o755)
        os.utime(path, (epoch, epoch), follow_symlinks=False)


def commit_epoch(commit, root=release_policy.REPO):
    return int(subprocess.check_output(["git", "-C", str(root), "show", "-s", "--format=%ct", commit],
                                       text=True).strip())


def deb(stage, version, base, workspace, epoch):
    root = workspace / "deb"
    payload = linux_payload(stage)
    write_tree(payload, root, epoch)
    needed, floor = linux_dependencies(root / "usr/bin/w2-client")
    control = root / "DEBIAN"
    control.mkdir()
    size = sum(len(data) for data in payload.values()) // 1024 + 1
    description = "\n".join(" " + line for line in DESCRIPTION.splitlines())
    (control / "control").write_text(
        f"Package: {PACKAGE}\nVersion: {deb_version(version)}\n"
        f"Architecture: amd64\nMaintainer: {MAINTAINER}\nInstalled-Size: {size}\n"
        f"Depends: {deb_depends(needed, floor)}\nConflicts: {FORMER_PACKAGE}\nReplaces: {FORMER_PACKAGE}\n"
        f"Section: games\nPriority: optional\n"
        f"Description: {SUMMARY}\n{description}\n")
    (control / "md5sums").write_text("".join(
        f"{hashlib.md5(payload[name]).hexdigest()}  {name}\n" for name in sorted(payload)))
    for path in control.iterdir():
        path.chmod(0o644)
    write_tree({}, root, epoch)
    result = base.with_name(base.name + ".deb")
    subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", str(root), str(result)],
                   check=True, env={**os.environ, "SOURCE_DATE_EPOCH": str(epoch)})
    return result


def rpm(stage, version, base, workspace, epoch):
    top = workspace / "rpm"
    for name in ("BUILD", "BUILDROOT", "RPMS", "SOURCES", "SPECS", "SRPMS"):
        (top / name).mkdir(parents=True)
    write_tree(linux_payload(stage), top / "SOURCES/payload", epoch)
    needed, floor = linux_dependencies(top / "SOURCES/payload/usr/bin/w2-client")
    version, release = rpm_version(version)
    requires = "".join(f"Requires: {name}\n" for name in rpm_requires(needed, floor))
    spec = top / f"SPECS/{PACKAGE}.spec"
    # No post-install scripts: the client bytes must equal the archive's.
    spec.write_text(f"""%global debug_package %{{nil}}
%global __os_install_post %{{nil}}
%global _build_id_links none
%global use_source_date_epoch_as_buildtime 1
%global clamp_mtime_to_source_date_epoch 1
%global _buildhost reproducible
Name: {PACKAGE}
Version: {version}
Release: {release}
Summary: {SUMMARY}
License: {RPM_LICENSE}
BuildArch: x86_64
AutoReqProv: no
Obsoletes: {FORMER_PACKAGE} <= 0.1.5
{requires}
%description
{DESCRIPTION}

%install
mkdir -p %{{buildroot}}
cp -a %{{_sourcedir}}/payload/. %{{buildroot}}/

%files
%defattr(-,root,root,-)
/usr/bin/w2-client
/{LINUX_DESKTOP}
/{LINUX_ICON}
/usr/share/doc/{PACKAGE}
""")
    subprocess.run(["rpmbuild", "-bb", "--define", f"_topdir {top}", str(spec)], check=True,
                   env={**os.environ, "SOURCE_DATE_EPOCH": str(epoch)})
    built = list((top / "RPMS").rglob("*.rpm"))
    if len(built) != 1:
        raise RuntimeError("Expected exactly one RPM")
    result = base.with_name(base.name + ".rpm")
    shutil.copyfile(built[0], result)
    return result


def wix_source(stage, version, path, icon=None):
    """Per-user MSI: the three archive files, generated icon and one Start menu shortcut.

    Valid for both WiX 3 and wixl: the architecture comes from the tool's x64
    option, each RemoveFolder sits in the directory it removes, and File
    sources are relative to the stage, which is the tool's working directory.
    """
    ET.register_namespace("", WIX)

    def add(parent, tag, **attributes):
        return ET.SubElement(parent, f"{{{WIX}}}{tag}", attributes)

    def guid(name):
        return str(uuid.uuid5(WINDOWS_NAMESPACE, name)).upper()

    def registry(component, name, **value):
        add(component, "RegistryValue", Root="HKCU", Key=WINDOWS_KEY, Name=name,
            **({"Type": "integer", "Value": "1", "KeyPath": "yes"} | value))

    icon_source = str(pathlib.Path(icon).resolve()) if icon is not None else "OpenCan.ico"
    root = ET.Element(f"{{{WIX}}}Wix")
    product = add(root, "Product", Id="*", Name=TITLE, Language="1033",
                  Version=version.partition("-")[0], Manufacturer=MAINTAINER.split(" <")[0],
                  UpgradeCode=guid("upgrade"))
    add(product, "Package", InstallerVersion="500", Compressed="yes", InstallScope="perUser",
        Description=SUMMARY)
    add(product, "MajorUpgrade", AllowSameVersionUpgrades="yes",
        DowngradeErrorMessage=f"A newer {TITLE} version is already installed.")
    add(product, "MediaTemplate", EmbedCab="yes")
    add(product, "Icon", Id=WINDOWS_ICON_ID, SourceFile=icon_source)
    add(product, "Property", Id="ARPPRODUCTICON", Value=WINDOWS_ICON_ID)
    location = add(product, "Property", Id="INSTALLDIR", Secure="yes")
    add(location, "RegistrySearch", Id="InstalledLocation", Root="HKCU", Key=WINDOWS_KEY,
        Name="InstallLocation", Type="raw", Win64="yes")
    target = add(product, "Directory", Id="TARGETDIR", Name="SourceDir")
    programs = add(add(target, "Directory", Id="LocalAppDataFolder"), "Directory",
                   Id="UserPrograms", Name="Programs")
    install = add(programs, "Directory", Id="INSTALLDIR", Name="OpenCan")
    components = []
    for index, name in enumerate(WINDOWS_FILES):
        component = add(install, "Component", Id=f"File{index}", Guid=guid(name), Win64="yes")
        add(component, "File", Id=f"F{index}", Name=name, Source=name)
        registry(component, f"File{index}")
        components.append(f"File{index}")
    cleanup = add(install, "Component", Id="Cleanup", Guid=guid("cleanup"), Win64="yes")
    registry(cleanup, "Cleanup")
    registry(cleanup, "InstallLocation", Type="string", Value="[INSTALLDIR]", KeyPath="no")
    add(cleanup, "RemoveFolder", Id="RemoveInstallDir", On="uninstall")
    programs_cleanup = add(programs, "Component", Id="ProgramsCleanup", Guid=guid("programs-cleanup"),
                           Win64="yes")
    registry(programs_cleanup, "ProgramsCleanup")
    add(programs_cleanup, "RemoveFolder", Id="RemoveUserPrograms", On="uninstall")
    menu = add(target, "Directory", Id="ProgramMenuFolder")
    shortcut = add(menu, "Component", Id="Shortcut", Guid=guid("shortcut"), Win64="yes")
    add(shortcut, "Shortcut", Id="ClientShortcut", Name=TITLE, Description=SUMMARY,
        Target="[INSTALLDIR]w2-client.exe", WorkingDirectory="INSTALLDIR",
        Icon=WINDOWS_ICON_ID)
    registry(shortcut, "Shortcut")
    feature = add(product, "Feature", Id="Complete", Title=TITLE, Level="1")
    for component in [*components, "Cleanup", "ProgramsCleanup", "Shortcut"]:
        add(feature, "ComponentRef", Id=component)
    ET.indent(root)
    ET.ElementTree(root).write(path, encoding="utf-8", xml_declaration=True)


# wixl before 0.103 drops Property/@Secure and MajorUpgrade/@AllowSameVersionUpgrades.
WIXL_MINIMUM = (0, 103)


def msi(stage, version, base, workspace, wix=None):
    """Build with WiX 3 when given its directory, otherwise with msitools' wixl."""
    wix = wix or os.environ.get("WIX")
    icon = workspace / "OpenCan.ico"
    icon.write_bytes(icon_gen.ico_bytes())
    source = workspace / f"{PACKAGE}.wxs"
    wix_source(stage, version, source, icon=icon)
    result = (base.with_name(base.name + ".msi")).resolve()
    if wix:
        tools = pathlib.Path(wix) / "bin"
        obj = workspace / f"{PACKAGE}.wixobj"
        subprocess.run([str(tools / "candle.exe"), "-nologo", "-arch", "x64", str(source.resolve()),
                        "-out", str(obj.resolve())], cwd=stage, check=True)
        # -spdb: light otherwise leaves a .wixpdb beside the MSI, which is not a release file.
        subprocess.run([str(tools / "light.exe"), "-nologo", "-spdb", str(obj.resolve()), "-out", str(result)],
                       cwd=stage, check=True)
        return result
    wixl = shutil.which("wixl")
    if not wixl:
        raise ValueError("MSI packaging needs wixl (msitools) or WiX 3: pass --wix or set WIX")
    reported = subprocess.run([wixl, "--version"], check=True, capture_output=True, text=True).stdout.strip()
    if tuple(int(part) for part in reported.split(".")[:2]) < WIXL_MINIMUM:
        raise ValueError(f"wixl {reported} is too old; MSI packaging needs msitools 0.103 or newer")
    subprocess.run([wixl, "-a", "x64", "-o", str(result), str(source.resolve())], cwd=stage, check=True)
    return result


def dmg(stage, version, base, workspace):
    source = workspace / "dmg"
    source.mkdir()
    shutil.copytree(stage / release_policy.MACOS_BUNDLE, source / release_policy.MACOS_BUNDLE)
    (source / "Applications").symlink_to("/Applications")
    for path in (release_policy.MACOS_README, release_policy.MACOS_NOTICES):
        shutil.copyfile(stage / path, source / pathlib.PurePosixPath(path).name)
    result = base.with_name(base.name + ".dmg")
    if shutil.which("hdiutil"):
        subprocess.run(["hdiutil", "create", "-volname", TITLE, "-srcfolder", str(source), "-ov",
                        "-format", "UDZO", str(result)], check=True)
        subprocess.run(["hdiutil", "verify", str(result)], check=True)
        return result
    # Off macOS: an ISO 9660 image with Rock Ridge (modes and the Applications
    # symlink) and Apple extensions, which macOS opens as a disk image.
    if not shutil.which("genisoimage"):
        raise ValueError("DMG packaging needs hdiutil (macOS) or genisoimage")
    subprocess.run(["genisoimage", "-quiet", "-V", TITLE, "-D", "-R", "-apple", "-no-pad",
                    "-o", str(result), str(source)], check=True)
    return result


def build(provenance_path, formats, wix=None, root=release_policy.REPO):
    provenance, archive, inspected = load(provenance_path, root)
    for kind in formats:
        if FORMATS.get(kind) != provenance["platform"]:
            raise ValueError(f"{kind} does not match the {provenance['platform']} archive")
    results = {}
    with tempfile.TemporaryDirectory(prefix="w2-installers-") as temporary:
        workspace = pathlib.Path(temporary)
        stage = extract(archive, inspected["files"], workspace / "archive")
        version, base = provenance["release_version"], archive.with_name(stem(archive))
        for kind in formats:
            if kind in ("deb", "rpm"):
                # Installed files carry the commit time, not the build time.
                epoch = commit_epoch(provenance["source_commit"], root)
                result = (deb if kind == "deb" else rpm)(stage, version, base, workspace, epoch)
            elif kind == "msi":
                result = msi(stage, version, base, workspace, wix)
            else:
                result = dmg(stage, version, base, workspace)
            write_checksum(result)
            results[kind] = {"path": result.name, "bytes": result.stat().st_size, "sha256": _digest(result)}
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("provenance", type=pathlib.Path, help="release_pipeline.py provenance JSON")
    parser.add_argument("--formats", required=True, help="comma-separated: deb,rpm | msi | dmg")
    parser.add_argument("--wix", help="WiX 3 installation directory (default: $WIX)")
    args = parser.parse_args()
    try:
        print(json.dumps(build(args.provenance, args.formats.split(","), args.wix), sort_keys=True))
    except (OSError, ValueError, RuntimeError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"package-installers: {error}\n")


if __name__ == "__main__":
    main()
