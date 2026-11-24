//! Proposed normal match work is owned by one cancellable worker. Only this
//! event-thread adoption boundary may commit the seed and replace a session.
use super::*;
use crate::StringErr;
use crate::hotseat_match::{MatchResourceSelection, PreparationJob, StartOrderRequest};

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Start,
    Rematch { reuse: bool, requested: Option<u32> },
}

pub(in crate::desktop) struct PendingPreparation {
    job: PreparationJob,
    kind: Kind,
    draft: MatchDraft,
    shell: Shell,
    view: View,
    session: Option<SessionId>,
    source: Option<Arc<NativeDirectory>>,
    resources: MatchResourceSelection,
    choices: crate::hotseat_match::SupportedMatchOptions,
    seed: Option<super::super::roster_seed::SeedProposal>,
    results: Option<super::super::match_ui::ResultsRequest>,
}

impl PendingPreparation {
    fn matches(&self, desktop: &DesktopShell) -> bool {
        self.view == desktop.shell.view()
            && self.session == desktop.shell.app().session().map(FrozenSession::id)
            && self.shell.same_match_inputs(&desktop.shell)
            && self.choices == desktop.hotseat_options
            && self.resources.landscape_path == desktop.scene_landscape_path
            && self.resources.sprite_archive_path == desktop.scene_sprite_archive_path
            && self
                .source
                .as_ref()
                .zip(desktop.source.as_ref())
                .is_some_and(|(old, current)| Arc::ptr_eq(old, current))
    }
}

impl DesktopShell {
    pub(in crate::desktop) fn cancel_hotseat_preparation(&mut self) -> bool {
        let Some(pending) = &mut self.hotseat.preparation else {
            return false;
        };
        if pending.job.cancelled() {
            return false;
        }
        pending.job.cancel();
        self.hotseat.message =
            "Match preparation cancelled. Previous selections are retained.".into();
        true
    }

    pub(super) fn begin_hotseat_preparation(
        &mut self,
        draft: MatchDraft,
        order: Option<StartOrderRequest>,
        kind: Kind,
    ) -> Result<bool, String> {
        if self.hotseat.preparation.is_some() {
            return Err("Wait for the previous match preparation to finish cancelling.".into());
        }
        if !self.hotseat.background_preparation {
            return Ok(false);
        }
        let proposal = self.prepare_roster_seed(&draft, order.is_some())?;
        let resources = MatchResourceSelection {
            landscape_path: self.scene_landscape_path.clone(),
            sprite_archive_path: self.scene_sprite_archive_path.clone(),
        };
        let engine = self.hotseat.factory.as_ref().ok_or(ENGINE_UNAVAILABLE)?;
        let landscape = engine.landscape_for(&resources.landscape_path);
        let launch = HotseatLaunch {
            new_seed: proposal.as_ref().map_or(0, |proposal| proposal.seed),
            start_order: order,
            setup: &self.shell,
            draft: &draft,
            data: self.source.as_ref(),
            scene: self.scene.as_deref(),
            resources: resources.clone(),
            choices: self.hotseat_options,
        };
        let job = self.hotseat.preparation_cache.spawn(launch, landscape)?;
        self.hotseat.preparation = Some(PendingPreparation {
            job,
            kind,
            draft,
            shell: self.shell.clone(),
            view: self.shell.view(),
            session: self.shell.app().session().map(FrozenSession::id),
            source: self.source.clone(),
            resources,
            choices: self.hotseat_options,
            seed: proposal,
            results: None,
        });
        self.hotseat.message = "Preparing the match…".into();
        Ok(true)
    }

    pub(super) fn finish_or_defer_preparation_request(
        &mut self,
        ctx: &ui::Context,
        request: super::super::match_ui::ResultsRequest,
        error: Option<&str>,
    ) {
        if error.is_none()
            && let Some(pending) = &mut self.hotseat.preparation
        {
            pending.results = Some(request);
        } else {
            super::super::match_ui::finish_results_request(ctx, request, error);
        }
    }

    pub(super) fn poll_hotseat_preparation(&mut self, ctx: &ui::Context) {
        let Some(pending) = &self.hotseat.preparation else {
            return;
        };
        let Some(prepared) = pending.job.poll() else {
            return;
        };
        let mut pending = self
            .hotseat
            .preparation
            .take()
            .expect("polled owned preparation");
        let result = (|| {
            if pending.job.cancelled() {
                return Err(
                    "Match preparation cancelled. Previous selections are retained.".to_owned(),
                );
            }
            if !pending.matches(self) {
                return Err("Setup or game data changed during preparation. Previous selections are retained.".to_owned());
            }
            let prepared = prepared?;
            validate_hud(&prepared.runtime.hud(), &pending.draft)?;
            if let Kind::Rematch {
                requested: Some(seed),
                ..
            } = pending.kind
                && prepared.acceptance.seed.value != seed
            {
                return Err("The prepared rematch changed your requested seed.".into());
            }
            if let Some(proposal) = pending.seed.take() {
                self.commit_roster_seed(proposal)?;
            }
            let session = match pending.kind {
                Kind::Start => {
                    let session = self.shell.start_match(prepared.acceptance)?;
                    self.begin_competition();
                    session
                }
                Kind::Rematch { reuse, .. } => {
                    let choice = if reuse {
                        RematchSeed::ReuseResolved
                    } else {
                        RematchSeed::Explicit(prepared.acceptance.seed.value)
                    };
                    self.shell
                        .continue_round(choice, prepared.acceptance)
                        .string_err()?
                }
            };
            self.activate_hotseat(session, prepared.runtime);
            Ok(())
        })();
        if let Some(request) = pending.results {
            super::super::match_ui::finish_results_request(
                ctx,
                request,
                result.as_ref().err().map(String::as_str),
            );
        }
        self.hotseat.message = result.err().unwrap_or_default();
        ctx.request_repaint();
    }

    pub(in crate::desktop) fn show_hotseat_preparation(&mut self, ctx: &ui::Context) {
        let Some(pending) = &self.hotseat.preparation else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(10));
        if pending.job.cancelled() {
            return;
        }
        let message = pending.job.message();
        let response = ui::Modal::new(ui::Id::new("normal-match-preparation"))
            .frame(
                ui::Frame::NONE
                    .fill(ui::Color32::from_rgb(192, 192, 192))
                    .stroke(ui::Stroke::new(1.0, ui::Color32::WHITE))
                    .inner_margin(10.0_f32),
            )
            .show(ctx, |ui| {
                super::super::frontend_ui::controls::classic_style(ui);
                ui.set_width((ctx.content_rect().width() - 40.0).clamp(200.0, 420.0));
                super::super::frontend_ui::controls::status(ui, message);
                ui.label("Your previous selections are retained until the match is ready.");
                let cancel = ui.button("Cancel match preparation");
                super::super::frontend_ui::controls::default_focus(ui, &cancel);
                cancel.clicked()
            });
        if response.inner || response.should_close() {
            self.cancel_hotseat_preparation();
            if let Some(pending) = &mut self.hotseat.preparation
                && let Some(request) = pending.results.take()
            {
                super::super::match_ui::finish_results_request(
                    ctx,
                    request,
                    Some(&self.hotseat.message),
                );
            }
        }
    }
}
