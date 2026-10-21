#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
compile_error!("The client currently targets desktop Linux, Windows, and macOS only.");

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn main() -> std::process::ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let mut asset_root = None;
    while let Some(argument) = arguments.next() {
        if argument == "--help" || argument == "-h" {
            println!(
                "Usage: w2-client [--asset-root <directory>]\nRuns the Worms 2 client with your original game data: offline matches, computer\nopponents, missions, editors and multiplayer. Without --asset-root, choose the\ndata folder in Settings."
            );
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
    match w2_client::desktop::run(asset_root) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Could not open the desktop window: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}
