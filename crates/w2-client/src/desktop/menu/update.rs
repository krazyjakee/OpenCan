//! Updates: a background look for a newer OpenCan release, a Home button when
//! one is out, and the dialog that installs it or points at its page.

use super::*;
use chrome::scoped;
use std::sync::{Arc, Mutex};
use theme::TextStyle;
use w2_update::{Install, Releases, Version};
use widgets::ButtonStyle;

const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, Default)]
pub(in crate::desktop) enum Phase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    /// The look could not happen or failed; says why.
    Unavailable(String),
    Available {
        version: Version,
        install: Install,
    },
    Downloading {
        version: Version,
        done: u64,
        total: Option<u64>,
    },
    /// The checked `.deb` or `.rpm` is with the system package manager,
    /// which asks the player for authorisation first.
    Installing(Version),
    Installed(Version),
    /// The checked Windows installer waits to be run.
    InstallerReady {
        version: Version,
        path: std::path::PathBuf,
    },
    Failed {
        version: Version,
        install: Install,
        message: String,
    },
}

/// The worker writes the phase; the menu reads a copy each frame.
#[derive(Default)]
pub(in crate::desktop) struct Updates {
    phase: Arc<Mutex<Phase>>,
    started: bool,
}

fn publish(shared: &Mutex<Phase>, phase: Phase) {
    if let Ok(mut current) = shared.lock() {
        *current = phase;
    }
}

fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

impl Updates {
    pub fn phase(&self) -> Phase {
        self.phase
            .lock()
            .map(|phase| phase.clone())
            .unwrap_or_default()
    }

    /// Looking, downloading, or waiting for the restart that finishes an
    /// update: no new look starts.
    fn busy(&self) -> bool {
        matches!(
            self.phase(),
            Phase::Checking
                | Phase::Downloading { .. }
                | Phase::Installing(_)
                | Phase::Installed(_)
                | Phase::InstallerReady { .. }
        )
    }

    fn spawn(&self, ctx: &ui::Context, work: impl FnOnce(&Mutex<Phase>) -> Phase + Send + 'static) {
        let shared = Arc::clone(&self.phase);
        let ctx = ctx.clone();
        let spawned = std::thread::Builder::new()
            .name("w2-update".into())
            .spawn(move || {
                let phase = work(&shared);
                publish(&shared, phase);
                ctx.request_repaint();
            });
        if let Err(error) = spawned {
            publish(
                &self.phase,
                Phase::Unavailable(format!("Could not start the update worker: {error}")),
            );
        }
    }

    /// Look once per launch, when the player allows it.
    pub fn check_once(&mut self, enabled: bool, ctx: &ui::Context) {
        if enabled && !self.started {
            self.check(ctx);
        }
    }

    pub fn check(&mut self, ctx: &ui::Context) {
        if self.busy() {
            return;
        }
        self.started = true;
        publish(&self.phase, Phase::Checking);
        self.spawn(ctx, |_| look());
    }

    fn download(&mut self, ctx: &ui::Context) {
        let (Phase::Available { version, install }
        | Phase::Failed {
            version, install, ..
        }) = self.phase()
        else {
            return;
        };
        if matches!(install, Install::Manual(_)) {
            return;
        }
        publish(
            &self.phase,
            Phase::Downloading {
                version,
                done: 0,
                total: None,
            },
        );
        let repaint = ctx.clone();
        self.spawn(ctx, move |shared| {
            let releases = Releases::github(CURRENT);
            let mut progress = |done, total| {
                publish(
                    shared,
                    Phase::Downloading {
                        version,
                        done,
                        total,
                    },
                );
                repaint.request_repaint();
            };
            let result = match &install {
                Install::InPlace(target) => releases
                    .download(version, &mut progress)
                    .and_then(|entries| w2_update::install(target, &entries))
                    .map(|()| Phase::Installed(version)),
                Install::Package(package) => releases
                    .download_package(version, *package, &mut progress)
                    .and_then(|path| {
                        publish(shared, Phase::Installing(version));
                        repaint.request_repaint();
                        let result = w2_update::install_package(*package, &path);
                        let _ = std::fs::remove_file(&path);
                        result
                    })
                    .map(|()| Phase::Installed(version)),
                _ => releases
                    .download_installer(version, &mut progress)
                    .map(|path| Phase::InstallerReady { version, path }),
            };
            match result {
                Ok(phase) => phase,
                Err(message) => Phase::Failed {
                    version,
                    install,
                    message,
                },
            }
        });
    }

    /// Hand the checked MSI to Windows Installer; the caller then quits.
    fn run_installer(&mut self) -> Result<(), String> {
        let Phase::InstallerReady { version, path } = self.phase() else {
            return Err("No installer is ready.".to_owned());
        };
        w2_update::run_installer(&path).inspect_err(|message| {
            publish(
                &self.phase,
                Phase::Failed {
                    version,
                    install: Install::Installer,
                    message: message.clone(),
                },
            );
        })
    }
}

/// Is a newer release out, and could this copy replace itself with it?
fn look() -> Phase {
    let exe = match w2_update::current_exe() {
        Ok(exe) => exe,
        Err(error) => return Phase::Unavailable(error),
    };
    if w2_update::developer_build(&exe) {
        return Phase::Unavailable("Development builds don't update themselves.".to_owned());
    }
    if w2_update::platform().is_none() {
        return Phase::Unavailable("No release is built for this platform.".to_owned());
    }
    w2_update::clean_previous(&exe);
    let current = Version::parse(CURRENT);
    match Releases::github(CURRENT).latest() {
        Ok(Some(version)) if current.is_none_or(|current| version > current) => Phase::Available {
            version,
            install: w2_update::plan(&exe),
        },
        Ok(_) => Phase::UpToDate,
        Err(error) => Phase::Unavailable(error),
    }
}

impl DesktopShell {
    /// Every frame: start the launch look once preferences are loaded.
    pub(in crate::desktop) fn sync_menu_updates(&mut self, ctx: &ui::Context) {
        // Tests never reach the network.
        if !cfg!(test) {
            let enabled = self.menu.settings.updates_allowed();
            self.menu.updates.check_once(enabled, ctx);
        }
    }

    /// Home's footer button, shown only once a newer release is out.
    pub(super) fn hub_update_button(&mut self, kit: &mut Kit, rect: Rect) {
        let label = match self.menu.updates.phase() {
            Phase::Available { version, .. } => format!("Update to {version}"),
            Phase::Downloading { done, total, .. } => match total {
                Some(total) if total > 0 => format!("Updating… {}%", done * 100 / total),
                _ => "Updating…".to_owned(),
            },
            Phase::Installing(_) => "Installing…".to_owned(),
            Phase::Installed(_) => "Restart to update".to_owned(),
            Phase::InstallerReady { .. } => "Install update".to_owned(),
            Phase::Failed { .. } => "Update failed".to_owned(),
            _ => return,
        };
        let state = kit.button(
            Id::new("menu-hub-update"),
            rect,
            &label,
            ButtonStyle::Primary,
            true,
        );
        if state.activated {
            self.menu.request(Request::Open(Dialog::Update));
        }
    }

    /// Settings, Data: the launch look switch and a look on demand.
    pub(super) fn update_status(&self) -> String {
        match self.menu.updates.phase() {
            Phase::Idle => format!("You have OpenCan {CURRENT}."),
            Phase::Checking => "Looking for a newer release…".to_owned(),
            Phase::UpToDate => format!("OpenCan {CURRENT} is the newest release."),
            Phase::Unavailable(reason) => reason,
            Phase::Available { version, .. } => {
                format!("OpenCan {version} is out. Home has the update.")
            }
            Phase::Downloading { version, .. } => format!("Downloading OpenCan {version}…"),
            Phase::Installing(version) => format!("Installing OpenCan {version}…"),
            Phase::InstallerReady { version, .. } => {
                format!("The OpenCan {version} installer is ready.")
            }
            Phase::Installed(version) => {
                format!("OpenCan {version} is installed. Restart to use it.")
            }
            Phase::Failed { message, .. } => message,
        }
    }

    pub(super) fn check_for_updates(&mut self, ctx: &ui::Context) {
        self.menu.updates.check(ctx);
    }

    pub(super) fn update_busy(&self) -> bool {
        self.menu.updates.busy()
    }

    pub(super) fn update_dialog(&mut self, kit: &mut Kit, screen: Rect, rem: f32) {
        let phase = self.menu.updates.phase();
        let inner = kit.modal_box(screen, vec2(34.0 * rem, 21.0 * rem), "Update", None, 0.0);
        let painter = kit.painter();
        let page = |version: Version| Releases::github(CURRENT).page(version);
        let (heading, body) = match &phase {
            Phase::Available {
                version,
                install: Install::InPlace(_),
            } => (
                format!("OpenCan {version} is out"),
                format!(
                    "You have {CURRENT}. Updating downloads it from GitHub, checks it and replaces this copy. Your settings, teams and progress stay."
                ),
            ),
            Phase::Available {
                version,
                install: Install::Installer,
            } => (
                format!("OpenCan {version} is out"),
                format!(
                    "You have {CURRENT}. Updating downloads its Windows installer from GitHub and checks it. OpenCan then closes while the installer updates it. Your settings, teams and progress stay."
                ),
            ),
            Phase::Available {
                version,
                install: Install::Package(package),
            } => (
                format!("OpenCan {version} is out"),
                format!(
                    "You have {CURRENT}. Updating downloads its .{} package from GitHub and checks it, then your system asks for your password so its package manager can install it. Restart OpenCan afterwards. Your settings, teams and progress stay.",
                    package.extension()
                ),
            ),
            Phase::Available {
                version,
                install: Install::Manual(reason),
            } => (
                format!("OpenCan {version} is out"),
                format!("You have {CURRENT}. {reason}:\n{}", page(*version)),
            ),
            Phase::Downloading {
                version,
                done,
                total,
            } => (
                format!("Downloading OpenCan {version}"),
                match total {
                    Some(total) => format!("{} of {}", megabytes(*done), megabytes(*total)),
                    None => megabytes(*done),
                },
            ),
            Phase::Installing(version) => (
                format!("Installing OpenCan {version}"),
                format!(
                    "Enter your password if your system asks, so its package manager can install the update. Cancelling leaves OpenCan {CURRENT} as it is."
                ),
            ),
            Phase::Installed(version) => (
                format!("OpenCan {version} is installed"),
                "Restart OpenCan to start using it.".to_owned(),
            ),
            Phase::InstallerReady { version, .. } => (
                format!("The OpenCan {version} installer is ready"),
                "OpenCan closes and the installer updates it. Start OpenCan again when the installer finishes.".to_owned(),
            ),
            Phase::Failed { message, .. } => (
                "The update didn't finish".to_owned(),
                format!("{message} OpenCan {CURRENT} is still in place."),
            ),
            _ => ("Updates".to_owned(), self.update_status()),
        };
        let mut y = inner.top();
        y += theme::text(
            &painter,
            pos2(inner.left(), y),
            &heading,
            1.3 * rem,
            TextStyle::DisplayPlain(theme::CRIMSON_DEEP),
        )
        .y;
        y += 0.8 * rem;
        y += theme::paragraph(
            &painter,
            pos2(inner.left(), y),
            inner.width(),
            &body,
            0.95 * rem,
            theme::INK,
        );
        if let Phase::Downloading { done, total, .. } = &phase {
            let bar = Rect::from_min_size(
                pos2(inner.left(), y + 1.0 * rem),
                vec2(inner.width(), 0.8 * rem),
            );
            let fraction = total.map_or(0.0, |total| *done as f32 / total.max(1) as f32);
            painter.rect_filled(bar, 0.4 * rem, theme::ink(0.12));
            painter.rect_filled(
                Rect::from_min_size(bar.min, vec2(bar.width() * fraction.min(1.0), bar.height())),
                0.4 * rem,
                theme::CRIMSON_DEEP,
            );
        }

        // Ghost on the left closes; the primary action, if any, is on the right.
        let (close_label, primary) = match &phase {
            Phase::Available {
                install: Install::InPlace(_) | Install::Installer | Install::Package(_),
                ..
            } => ("Later", Some("Update")),
            Phase::Available {
                install: Install::Manual(_),
                ..
            } => ("Close", Some("Copy link")),
            Phase::Failed {
                install: Install::InPlace(_) | Install::Installer | Install::Package(_),
                ..
            } => ("Close", Some("Try again")),
            Phase::Installed(_) => ("Later", Some("Quit now")),
            Phase::InstallerReady { .. } => ("Later", Some("Install now")),
            Phase::Downloading { .. } | Phase::Installing(_) => ("Hide", None),
            _ => ("Close", None),
        };
        let buttons_y = inner.bottom() - 3.4 * rem;
        let width = 9.0 * rem;
        let close = match primary {
            Some(_) => Rect::from_min_size(
                pos2(inner.center().x - width - 0.5 * rem, buttons_y),
                vec2(width, 3.0 * rem),
            ),
            None => Rect::from_min_size(
                pos2(inner.center().x - width / 2.0, buttons_y),
                vec2(width, 3.0 * rem),
            ),
        };
        let action = Rect::from_min_size(
            pos2(inner.center().x + 0.5 * rem, buttons_y),
            vec2(width, 3.0 * rem),
        );
        let (closed, acted) = scoped(kit, |kit| {
            kit.nav.prefer(Id::new(if primary.is_some() {
                "menu-update-action"
            } else {
                "menu-update-close"
            }));
            let closed = kit
                .button(
                    Id::new("menu-update-close"),
                    close,
                    close_label,
                    ButtonStyle::Ghost,
                    true,
                )
                .activated;
            let acted = primary.is_some_and(|label| {
                kit.button(
                    Id::new("menu-update-action"),
                    action,
                    label,
                    ButtonStyle::Primary,
                    true,
                )
                .activated
            });
            (closed, acted)
        });
        if closed {
            self.menu.request(Request::Close);
        }
        if !acted {
            return;
        }
        match phase {
            Phase::Available {
                version,
                install: Install::Manual(_),
            } => {
                kit.ui.ctx().copy_text(page(version));
                kit.toast("Link copied", "Paste it into your browser.");
            }
            Phase::Installed(_) => self.menu.request(Request::Quit),
            // Close at once, without the quit fade: the installer replaces
            // this client's files as soon as it gets going.
            Phase::InstallerReady { .. } => {
                if self.menu.updates.run_installer().is_ok() {
                    self.worker.cancel();
                    kit.ui.ctx().send_viewport_cmd(ui::ViewportCommand::Close);
                }
            }
            _ => {
                let ctx = kit.ui.ctx().clone();
                self.menu.updates.download(&ctx);
            }
        }
    }
}
