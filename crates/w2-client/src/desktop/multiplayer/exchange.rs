//! The joiner's check of the host's Setup: its local game data must
//! match, and an editor terrain is rebuilt from the host's recipe. The check
//! runs off the UI thread; until it passes the player cannot become ready,
//! and leaving cancels the exchange without touching libraries or Setup.
use super::*;

impl DesktopShell {
    /// Start or finish the local check for the received Setup, and show the
    /// transfer's progress, the check or its failure.
    pub(super) fn joiner_setup_status(&mut self, ui: &mut ui::Ui, setup: Option<&NetworkSetup>) {
        let Some(setup) = setup else {
            if let Phase::Lobby(Lobby::Guest(guest)) = &self.multiplayer.phase
                && let Some((received, total)) = guest.setup_progress()
            {
                ui.label(format!(
                    "Receiving the host's Setup: {received} of {total} parts."
                ));
            }
            return;
        };
        let digest = setup.digest().unwrap_or([0; 32]);
        self.check_host_setup(digest, setup);
        match &self.multiplayer.verified {
            Some((checked, Err(error))) if *checked == digest => {
                ui.add(ui::Label::new(error.clone()).wrap());
            }
            Some((checked, Ok(()))) if *checked == digest => {}
            _ => {
                ui.label(if setup.terrain.is_some() {
                    "Rebuilding the host's terrain from your game data…"
                } else {
                    "Checking the host's Setup against your game data…"
                });
                ui.ctx().request_repaint();
            }
        }
    }

    pub(super) fn check_host_setup(&mut self, digest: [u8; 32], setup: &NetworkSetup) {
        if self
            .multiplayer
            .verified
            .as_ref()
            .is_some_and(|(checked, _)| *checked == digest)
        {
            return;
        }
        if let Some((pending, receiver)) = &self.multiplayer.checking
            && *pending == digest
        {
            match receiver.try_recv() {
                Ok(result) => {
                    self.multiplayer.verified = Some((
                        digest,
                        result.map(|pixels| {
                            self.multiplayer.joiner_view.preview = Some((digest, pixels));
                        }),
                    ));
                    self.multiplayer.checking = None;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    self.multiplayer.verified =
                        Some((digest, Err("The Setup check stopped unexpectedly.".into())));
                    self.multiplayer.checking = None;
                }
            }
            return;
        }
        self.multiplayer.verified = None;
        let Some(source) = self.source.clone() else {
            self.multiplayer.verified = Some((
                digest,
                Err("Choose the game data folder to check the host's Setup.".into()),
            ));
            return;
        };
        let (sender, receiver) = channel();
        let setup = setup.clone();
        std::thread::spawn(move || {
            let _ = sender.send(setup.prepare_start(source.as_ref()).map(|prepared| {
                let image = prepared.resources.scene.terrain_image();
                Arc::new(ui::ColorImage::from_rgba_unmultiplied(
                    [usize::from(image.width), usize::from(image.height)],
                    &image.rgba,
                ))
            }));
        });
        self.multiplayer.checking = Some((digest, receiver));
    }
}
