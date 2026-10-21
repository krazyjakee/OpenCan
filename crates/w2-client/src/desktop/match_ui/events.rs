//! Non-audio descriptions of actual committed cues, before playback outcome.
//! Asset names are recovered cue identities, never invented spoken transcripts.
use crate::cue_audio::producer::MatchDescriptionCommit;
use crate::cue_audio::{ActorAudioIdentity, EntityAudioIdentity};
use std::collections::VecDeque;
use w2_app::SessionId;
use w2_ui as ui;

mod gameplay;
use gameplay::GameplayLog;
pub(crate) use gameplay::{GameplayNotice, project_gameplay_notices};

const MAX_CAPTIONS: usize = 8;
const MAX_CAPTION_CHARS: usize = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptionOrigin {
    Actor(ActorAudioIdentity),
    Team(u32),
    Entity(EntityAudioIdentity),
    Environment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CaptionEvent {
    pub(crate) origin: CaptionOrigin,
    pub(crate) cue: u32,
    pub(crate) banked: bool,
    pub(crate) asset: Option<&'static str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CaptionLine {
    serial: u64,
    text: String,
    mapped: bool,
    cue: u32,
    entity: Option<EntityAudioIdentity>,
}

pub(in crate::desktop) struct CaptionLog {
    session: SessionId,
    last_serial: Option<u64>,
    lines: VecDeque<CaptionLine>,
    gameplay: GameplayLog,
    fall_visual_notice: Option<&'static str>,
}

impl CaptionLog {
    pub(in crate::desktop) fn new(session: SessionId) -> Self {
        Self {
            session,
            last_serial: None,
            lines: VecDeque::with_capacity(MAX_CAPTIONS),
            gameplay: GameplayLog::default(),
            fall_visual_notice: None,
        }
    }

    pub(in crate::desktop) fn observe(&mut self, commit: &MatchDescriptionCommit) {
        if !commit.belongs_to_session(self.session) {
            return;
        }
        if self.last_serial.is_some_and(|last| commit.serial() <= last) {
            return;
        }
        self.gameplay.observe(commit.serial(), commit.gameplay());
        //These are visual event descriptions, never spoken transcripts. The
        //same committed23/24 rows now also reach the real task7 sprite owner.
        self.fall_visual_notice = commit
            .visual_requests()
            .iter()
            .rev()
            .find_map(|(_, request)| match (request.tag, request.words[2]) {
                (23, 0x297 | 0x298) => Some(" A worm landing impact effect was committed."),
                (23, 0x299) => Some(" A worm skid effect was committed."),
                _ => None,
            });
        self.accept(commit.serial(), commit.sounds());
    }

    fn accept(&mut self, serial: u64, events: impl Iterator<Item = CaptionEvent>) {
        if self.last_serial.is_some_and(|last| serial <= last) {
            return;
        }
        self.last_serial = Some(serial);
        for event in events {
            if self.lines.len() == MAX_CAPTIONS {
                self.lines.pop_front();
            }
            let (origin, entity) = match event.origin {
                CaptionOrigin::Actor(actor) => {
                    (format!("Team {} worm {}", actor.team, actor.worm), None)
                }
                CaptionOrigin::Team(team) => (format!("Team {team}"), None),
                CaptionOrigin::Entity(identity) => ("World".to_owned(), Some(identity)),
                CaptionOrigin::Environment => ("Environment".to_owned(), None),
            };
            let kind = if event.banked { "Voice" } else { "Sound" };
            let detail = event
                .asset
                .map(asset_label)
                .unwrap_or_else(|| "Undescribed sound".to_owned());
            let text = format!("{origin} · {kind}: {detail}")
                .chars()
                .take(MAX_CAPTION_CHARS)
                .collect();
            self.lines.push_back(CaptionLine {
                serial,
                text,
                mapped: event.asset.is_some(),
                cue: event.cue,
                entity,
            });
        }
    }

    /// The latest match event and sound description, for the captions shown
    /// over the immersive match view. Read-only; never re-announces.
    pub(in crate::desktop) fn overlay_lines(&self) -> Vec<String> {
        self.gameplay
            .latest()
            .into_iter()
            .chain(self.lines.back().map(|line| line.text.clone()))
            .collect()
    }

    pub(in crate::desktop) fn draw(&self, ui: &mut ui::Ui) {
        self.gameplay.draw(ui, self.session);
        let Some(latest) = self.lines.back() else {
            return;
        };
        ui.push_id(("committed-sound-descriptions", self.session), |ui| {
            let line = ui.label(&latest.text);
            ui.ctx().accesskit_node_builder(line.id, |node| {
                node.set_label("Latest sound description");
                node.set_value(latest.text.clone());
                node.set_live(ui::accesskit::Live::Polite);
                node.set_live_atomic();
                let mut description = if latest.mapped {
                    "A description of the committed sound cue, not a transcription of spoken words.".to_owned()
                } else { format!("Committed cue {:#x} has no recovered asset mapping; a non-audio fallback is shown.", latest.cue) };
                if let Some(notice) = self.fall_visual_notice {
                    description.push_str(notice);
                }
                if let Some(entity) = latest.entity {
                    description.push_str(&format!(" World appearance {}.", entity.appearance));
                }
                node.set_description(description);
            });
            ui.collapsing("Recent sound descriptions", |ui| {
                for (index, line) in self.lines.iter().enumerate() {
                    ui.push_id((line.serial, index), |ui| { ui.label(&line.text); });
                }
            });
        });
    }
}

fn asset_label(asset: &str) -> String {
    let stem = asset.strip_suffix(".wav").unwrap_or(asset);
    let mut text = String::new();
    let mut previous = None;
    for character in stem.chars() {
        if previous.is_some_and(|previous: char| {
            previous.is_ascii_lowercase()
                && (character.is_ascii_uppercase() || character.is_ascii_digit())
        }) {
            text.push(' ');
        }
        text.push(character);
        previous = Some(character);
    }
    text
}
