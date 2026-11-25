#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
compile_error!("The client currently targets desktop Linux, Windows, and macOS only.");

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
const MAX_CRASH_LOG_BYTES: usize = 8192;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
static ERROR_DIALOG_SHOWN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let mut asset_root = None;
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            println!(
                "Usage: w2-client [--asset-root <directory>]\n\
                 Runs OpenCan, a modern Worms 2 client with your original game data: offline\n\
                 matches, computer opponents, missions, editors and multiplayer. Without\n\
                 --asset-root, choose the data folder in Settings.\n\n\
                 Options:\n  \
                 --asset-root <directory>  Use this Worms 2 game-data folder\n  \
                 -V, --version             Print version information and exit\n  \
                 -h, --help                Print this help message and exit"
            );
            return std::process::ExitCode::SUCCESS;
        }
        if argument == "--version" || argument == "-V" {
            println!("OpenCan {}", env!("CARGO_PKG_VERSION"));
            return std::process::ExitCode::SUCCESS;
        }
        if argument != "--asset-root" || asset_root.is_some() {
            eprintln!("Unknown or repeated option. Use --help for usage.");
            return std::process::ExitCode::FAILURE;
        }
        let Some(path) = arguments.next().and_then(|value| value.into_string().ok()) else {
            eprintln!("--asset-root requires a Unicode folder path.");
            return std::process::ExitCode::FAILURE;
        };
        if path.is_empty() || path.chars().count() > w2_client::shell::MAX_PATH_CHARS {
            eprintln!("The folder path must contain 1 through 4096 characters.");
            return std::process::ExitCode::FAILURE;
        }
        asset_root = Some(path);
    }
    install_panic_hook();
    match w2_client::desktop::run(asset_root) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            let message = error.to_string();
            let report = format_startup_report(&message);
            let log_path = write_crash_log(&report);
            eprintln!("Could not open the desktop window: {message}");
            if let Some(path) = &log_path {
                eprintln!("Crash log written to: {}", path.display());
            }
            maybe_show_error_dialog(
                "OpenCan Startup Error",
                &format_dialog_message("OpenCan could not start:", &message, log_path.as_deref()),
            );
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("unknown panic payload");
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()));
        let report = format_panic_report(location.as_deref(), payload);
        let log_path = write_crash_log(&report);
        eprintln!("{report}");
        if let Some(path) = &log_path {
            eprintln!("Crash log written to: {}", path.display());
        }
        maybe_show_error_dialog(
            "OpenCan Error",
            &format_dialog_message(
                "OpenCan encountered an unexpected error and must close:",
                payload,
                log_path.as_deref(),
            ),
        );
    }));
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn format_panic_report(location: Option<&str>, payload: &str) -> String {
    let where_at = location.unwrap_or("unknown");
    format!(
        "OpenCan {} panic\nLocation: {where_at}\nMessage: {payload}\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn format_startup_report(error: &str) -> String {
    format!(
        "OpenCan {} startup error\nError: {error}\n",
        env!("CARGO_PKG_VERSION")
    )
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn format_dialog_message(
    heading: &str,
    detail: &str,
    log_path: Option<&std::path::Path>,
) -> String {
    let detail = truncate_utf8(detail, 1024);
    let mut message = format!("{heading}\n\n{detail}");
    if let Some(path) = log_path {
        message.push_str(&format!("\n\nDetails were written to:\n{}", path.display()));
    }
    message.push_str("\n\nSee RECOVERY_GUIDE.md for troubleshooting and recovery steps.");
    message
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn write_crash_log(report: &str) -> Option<std::path::PathBuf> {
    let path = w2_client::desktop::crash_log_path()?;
    write_crash_log_to(&path, report).then_some(path)
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn write_crash_log_to(path: &std::path::Path, report: &str) -> bool {
    if let Some(parent) = path.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    match std::fs::symlink_metadata(path) {
        Ok(meta) if !meta.is_file() => return false,
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return false,
    }
    let bounded = truncate_utf8(report, MAX_CRASH_LOG_BYTES);
    std::fs::write(path, bounded.as_bytes()).is_ok()
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn error_dialogs_enabled() -> bool {
    if std::env::var_os("OPENCAN_NO_ERROR_DIALOG").is_some() {
        return false;
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return false;
    }
    true
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn maybe_show_error_dialog(title: &str, message: &str) {
    if !error_dialogs_enabled() {
        return;
    }
    if ERROR_DIALOG_SHOWN.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    w2_ui::show_error_dialog(title, message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_utf8_on_character_boundaries() {
        assert_eq!(truncate_utf8("hello", 10), "hello");
        assert_eq!(truncate_utf8("héllo", 2), "h");
        assert_eq!(truncate_utf8("héllo", 3), "hé");
    }

    #[test]
    fn formats_concise_crash_reports_and_dialog_text() {
        let panic_report = format_panic_report(Some("src/foo.rs:12:5"), "boom");
        assert!(panic_report.contains(env!("CARGO_PKG_VERSION")));
        assert!(panic_report.contains("src/foo.rs:12:5"));
        assert!(panic_report.contains("boom"));

        let startup_report = format_startup_report("No graphics adapter");
        assert!(startup_report.contains(env!("CARGO_PKG_VERSION")));
        assert!(startup_report.contains("No graphics adapter"));

        let path = std::path::Path::new("/tmp/crash-last.log");
        let dialog = format_dialog_message("OpenCan could not start:", "GPU error", Some(path));
        assert!(dialog.contains("crash-last.log"));
        assert!(dialog.contains("RECOVERY_GUIDE.md"));
    }

    #[test]
    fn writes_and_bounds_crash_log_file() {
        let dir = std::env::temp_dir().join(format!(
            "opencan-crash-log-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("crash-last.log");
        let oversized = "x".repeat(MAX_CRASH_LOG_BYTES + 256);
        assert!(write_crash_log_to(&path, &oversized));
        let written = std::fs::read(&path).unwrap();
        assert_eq!(written.len(), MAX_CRASH_LOG_BYTES);

        assert!(write_crash_log_to(&path, "short\n"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "short\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
