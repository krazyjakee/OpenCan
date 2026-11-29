//! Presentation-only access for the desktop network runtime. Nothing here
//! admits a command, advances a tick or changes canonical state: audio and
//! description commits are drained, the view is drawn and targeting is
//! proposed for the session to send.
use super::*;
use crate::cue_audio::producer::{MatchDescriptionCommit, MovementAudioCommit};
use crate::desktop::hotseat::{HotseatAction, HotseatRuntime};

impl NetworkMatch {
    pub(crate) fn bind_presentation_source(
        &mut self,
        source: std::sync::Arc<w2_assets::NativeDirectory>,
    ) -> Result<(), String> {
        self.runtime.network_bind_source(source)
    }

    ///45bd70: own human teams, CPU teams and observers see the quantity;
    ///another human player's weapon/control quantity stays private locally.
    pub(crate) fn quantity_visible(&self, team: u32) -> bool {
        self.coordinator.is_observer()
            || team
                .checked_sub(1)
                .and_then(|team| self.coordinator.config().teams.get(team as usize))
                .is_some_and(|controller| {
                    quantity_visible(*controller, self.coordinator.local_peer(), false)
                })
    }
    pub(super) fn bind_stock_visibility(&mut self) {
        let visible = core::array::from_fn(|team| self.quantity_visible(team as u32 + 1));
        self.runtime.network_stock_visibility(visible);
    }
    pub(crate) fn presentation_hud(&self) -> crate::desktop::hotseat::HotseatHud {
        let mut hud = self.runtime.hud();
        if let Some(owner) = self.owner()
            && !self.quantity_visible(u32::from(owner.team))
        {
            //41a540 gates only the positive ammunition suffix. Weapon name,
            //fuse, bounce and aiming observations are not suppressed.
            for weapon in &mut hud.weapons {
                weapon.ammunition = None;
            }
        }
        hud
    }

    /// Bind the audio projection to the frozen app session.
    pub(crate) fn activate_presentation(&mut self, session: w2_app::SessionId) {
        HotseatRuntime::activated(&mut self.runtime, session);
    }
    /// Presentation-only sub-tick interpolation fraction; never touches lockstep state.
    pub(crate) fn sample_motion(
        &mut self,
        debt: std::time::Duration,
        interval: std::time::Duration,
        paused: bool,
    ) {
        self.runtime.network_sample_motion(debt, interval, paused);
    }
    /// A presentation-only original sound; never a lockstep input.
    pub(crate) fn presentation_effect(&mut self, words: [u32; 5]) {
        HotseatRuntime::presentation_effect(&mut self.runtime, words);
    }
    pub(crate) fn drain_audio(&mut self, present: &mut dyn FnMut(&MovementAudioCommit)) {
        HotseatRuntime::drain_audio(&mut self.runtime, present);
    }
    pub(crate) fn drain_descriptions(&mut self, present: &mut dyn FnMut(&MatchDescriptionCommit)) {
        let config = self.coordinator.config();
        let local = self.coordinator.local_peer();
        let observer = self.coordinator.is_observer();
        let visible: Vec<bool> = config
            .teams
            .iter()
            .map(|controller| quantity_visible(*controller, local, observer))
            .collect();
        HotseatRuntime::drain_descriptions(&mut self.runtime, &mut |commit| {
            let filtered = commit.filtered_gameplay(|notice| {
                use crate::desktop::match_ui::GameplayNotice;
                use w2_sim::world_objects::CratePickupNotice;
                match notice {
                    //4151a0 gates weapon/special contents after inventory
                    //mutation. Its health-crate branch does not use45bd70.
                    GameplayNotice::CrateCollected { team, contents, .. }
                        if !matches!(contents, CratePickupNotice::Health(_)) =>
                    {
                        team.checked_sub(1)
                            .and_then(|team| visible.get(team as usize))
                            .copied()
                            .unwrap_or(false)
                    }
                    _ => true,
                }
            });
            let filtered = filtered.map_gameplay(|notice| status_for_view(notice, &visible));
            present(&filtered);
        });
    }
    pub(crate) fn configure_music(
        &mut self,
        playlist: crate::cue_audio::music::SourceMusicPlaylist,
    ) {
        HotseatRuntime::configure_music(&mut self.runtime, playlist);
    }
    pub(crate) fn take_music(&mut self) -> Option<crate::cue_audio::music::SourceMusicPlaylist> {
        HotseatRuntime::take_music(&mut self.runtime)
    }
    pub(crate) fn music_status_requested(&mut self) -> bool {
        HotseatRuntime::music_status_requested(&mut self.runtime)
    }
    pub(crate) fn draw_match_menu_marker(
        &mut self,
        painter: &w2_ui::Painter,
        position: w2_ui::Pos2,
    ) -> Result<bool, String> {
        HotseatRuntime::draw_match_menu_marker(&mut self.runtime, painter, position)
    }
    pub(crate) fn draw_status(&mut self, ui: &mut w2_ui::Ui) {
        HotseatRuntime::draw_status(&mut self.runtime, ui);
    }
    pub(crate) fn graphics_unavailable(&mut self) {
        HotseatRuntime::graphics_unavailable(&mut self.runtime);
    }
    /// Camera-only classic shortcuts (centre on worm, scene detail).
    pub(crate) fn camera(&mut self, shortcut: crate::desktop::Shortcut) -> Result<(), String> {
        HotseatRuntime::classic_view(&mut self.runtime, shortcut)
    }
    pub(crate) fn overlay_changed(&mut self, open: bool) {
        HotseatRuntime::classic_overlay_changed(&mut self.runtime, open);
    }
    pub(crate) fn weapon_palette_changed(&mut self, open: bool) {
        HotseatRuntime::weapon_palette_changed(&mut self.runtime, open);
    }
    pub(crate) fn draw_weapon_palette_pointer(
        &mut self,
        painter: &w2_ui::Painter,
        position: w2_ui::Pos2,
    ) -> Result<bool, String> {
        HotseatRuntime::draw_weapon_palette_pointer(&mut self.runtime, painter, position)
    }

    /// Draw, returning the local player's targeting proposals when allowed.
    pub(crate) fn draw_proposals(
        &mut self,
        ui: &mut w2_ui::Ui,
        display_elapsed: std::time::Duration,
        targeting: bool,
    ) -> Result<Vec<HotseatAction>, NetworkError> {
        self.bind_stock_visibility();
        self.runtime
            .network_draw_proposals(ui, display_elapsed, targeting)
            .map_err(NetworkError::Presentation)
    }
}

///Keep every public41a540 operand while projecting only its positive16c suffix.
fn status_for_view(
    notice: crate::desktop::match_ui::GameplayNotice,
    visible: &[bool],
) -> crate::desktop::match_ui::GameplayNotice {
    use crate::desktop::match_ui::GameplayNotice;
    match notice {
        GameplayNotice::ActorStatus {
            team,
            physical,
            stock,
            fuse_seconds,
            high_bounce,
            quantity,
        } => {
            let admitted = team
                .checked_sub(1)
                .and_then(|team| visible.get(team as usize))
                .copied()
                .unwrap_or(false);
            GameplayNotice::ActorStatus {
                team,
                physical,
                stock: stock.filter(|stock| *stock > 0 && admitted),
                fuse_seconds,
                high_bounce,
                quantity,
            }
        }
        notice => notice,
    }
}

fn quantity_visible(controller: w2_net::Controller, local: w2_net::PeerId, observer: bool) -> bool {
    observer
        || match controller {
            w2_net::Controller::Human(peer) => peer == local,
            w2_net::Controller::Cpu { .. } => true,
        }
}
