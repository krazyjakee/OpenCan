//! Ordinary Results interaction; real preparation/activation remains with the
//! existing desktop rematch owner. No clock, job or gameplay command is added.
use super::state::{self, Focus, Phase, SeedSelection, State};
pub(in crate::desktop) use super::state::{ResultsCommand, ResultsOwner, ResultsRequest};
use super::{report, results_panel};
use crate::desktop::{
    frontend_ui::{MenuPanel, controls},
    hotseat::{HotseatHud, HotseatResult},
};
use w2_app::{
    RematchSeed,
    round_series::{MAX_RETAINED_ROUNDS, RoundSeries},
};
use w2_ui as ui;

const STATE_KEY: &str = "ordinary-round67-results-control-owner";

pub(in crate::desktop) struct ResultsView<'a> {
    pub owner: ResultsOwner,
    pub continuation: Option<super::BetweenRoundView<'a>>,
    pub hud: &'a HotseatHud,
    pub result: &'a HotseatResult,
    pub series: Option<&'a RoundSeries>,
    pub completed_seed: u32,
    pub factory_available: bool,
    pub resource_busy: bool,
    pub message: &'a str,
    pub restore_focus: bool,
    pub captions: Option<&'a crate::desktop::match_ui::CaptionLog>,
}

fn load(ctx: &ui::Context, owner: ResultsOwner) -> State {
    ctx.data(|data| data.get_temp::<State>(ui::Id::new(STATE_KEY)))
        .filter(|state| state.owner == owner)
        .unwrap_or_else(|| State::new(owner))
}

fn store(ctx: &ui::Context, state: State) {
    // One bounded state, replaced on session/report changes, not one cache per
    // round. It owns no runtime, history, assets, jobs, input or audio handles.
    ctx.data_mut(|data| data.insert_temp(ui::Id::new(STATE_KEY), state));
}

pub(in crate::desktop) fn finish_results_request(
    ctx: &ui::Context,
    request: ResultsRequest,
    error: Option<&str>,
) {
    let Some(mut state) = ctx.data(|data| data.get_temp::<State>(ui::Id::new(STATE_KEY))) else {
        return;
    };
    if state.owner != request.owner {
        return;
    }
    state.finish(request, error);
    store(ctx, state);
}

/// Where a Results owner stands, for the modern menu's Results page.
pub(in crate::desktop) struct ResultsProgress {
    /// Why the next round cannot start now, if it cannot.
    pub blocked: Option<&'static str>,
    /// The last attempt to start the next round failed.
    pub failure: Option<String>,
    /// A request is being carried out, or Results was left.
    pub busy: bool,
}

/// The owner's state as the original report keeps it; a new terminal renews
/// a finished state just as the report does.
pub(in crate::desktop) fn results_progress(
    ctx: &ui::Context,
    view: &ResultsView<'_>,
) -> ResultsProgress {
    let mut state = load(ctx, view.owner);
    if view.restore_focus && matches!(state.phase, Phase::Completed) {
        state = State::new(view.owner);
    }
    let progress = ResultsProgress {
        blocked: disabled_reason(view, &state),
        failure: match &state.phase {
            Phase::Failed { message, .. } | Phase::FailedOriginal { message } => {
                Some(message.clone())
            }
            _ => None,
        },
        busy: state.preparing() || matches!(state.phase, Phase::Completed),
    };
    store(ctx, state);
    progress
}

/// Ask for one command through the same guarded state as the original
/// report: at most one per frame, none while one is being carried out.
pub(in crate::desktop) fn request_results(
    ctx: &ui::Context,
    owner: ResultsOwner,
    command: ResultsCommand,
) -> Option<ResultsRequest> {
    let mut state = load(ctx, owner);
    let request = state.request(command, ctx.cumulative_frame_nr());
    store(ctx, state);
    request
}

/// Parse a typed rematch seed as the original report does.
pub(in crate::desktop) fn rematch_seed(text: &str) -> Result<u32, &'static str> {
    state::explicit_seed(text)
}

fn series_decided(view: &ResultsView<'_>) -> bool {
    view.series
        .is_some_and(|series| series.scoring().winner().is_some())
}

pub(super) fn disabled_reason(view: &ResultsView<'_>, state: &State) -> Option<&'static str> {
    if state.preparing() {
        Some("The next round is being prepared.")
    } else if view.resource_busy {
        Some("Finish the current resource operation before preparing another round.")
    } else if !view.factory_available {
        Some("The normal match engine is unavailable. Results are retained.")
    } else if view.series.is_none() {
        Some("The completed round history is unavailable. Results are retained.")
    } else if series_decided(view) {
        Some("The series winner is decided. Return to setup to start a new series.")
    } else if view
        .series
        .is_some_and(|series| series.rounds().len() == MAX_RETAINED_ROUNDS)
    {
        Some("The retained round history is full. Return to setup to start another series.")
    } else {
        None
    }
}

fn button(
    ui: &mut ui::Ui,
    state: &mut State,
    focus: Focus,
    label: &str,
    enabled: bool,
) -> ui::Response {
    let size = ui::vec2(ui.available_width().clamp(100.0, 292.0), 20.0);
    let (rect, _) = ui.allocate_exact_size(size, ui::Sense::hover());
    let restore = state.focus == Some(focus);
    if restore && enabled {
        state.focus = None;
    }
    controls::button(
        ui,
        rect,
        (STATE_KEY, label),
        label,
        enabled,
        restore && enabled,
    )
}

/// Render from authoritative snapshots, returning at most one scoped request.
/// The caller dispatches after this borrow ends through the existing atomic
/// rematch/back owner and reports its actual result using finish_results_request.
pub(in crate::desktop) fn results_controls(
    ui: &mut ui::Ui,
    panel: Option<&MenuPanel>,
    view: ResultsView<'_>,
    seed_text: &mut String,
) -> Option<ResultsRequest> {
    let mut state = load(ui.ctx(), view.owner);
    // A network rematch installs a fresh session-only Shell whose local
    // session/report numbers can repeat. The live owner's new-terminal
    // notification starts a new presentation lifetime even with those numbers.
    if view.restore_focus && matches!(state.phase, Phase::Completed) {
        state = State::new(view.owner);
    }
    if view.restore_focus {
        state.focus = Some(Focus::Same);
    }
    let frame = ui.ctx().cumulative_frame_nr();
    let mut request = None;
    let proposal_changed = state.selection == SeedSelection::Explicit
        || seed_text.trim() != view.completed_seed.to_string()
        || matches!(
            state.phase,
            Phase::Failed { .. } | Phase::FailedOriginal { .. }
        );
    if ui.input_mut(|input| input.consume_key(ui::Modifiers::NONE, ui::Key::Escape)) {
        if proposal_changed {
            state.cancel_proposal(seed_text, view.completed_seed, view.message);
        } else if !state.preparing() {
            request = state.request(ResultsCommand::BackToSetup, frame);
        }
    }
    if series_decided(&view) && state.focus == Some(Focus::Same) {
        // The newly decided series has no enabled continuation. Restore the
        // existing Back control, including after cancelling a stale proposal.
        state.focus = Some(Focus::Back);
    }
    let between_round = view.continuation.is_some()
        && view.series.is_some_and(|series| {
            let scoring = series.scoring();
            scoring.normal_target().is_some() && scoring.winner().is_none()
        });
    if between_round
        && state.between_round
        && let Some(panel) = panel
    {
        if request.is_none() {
            request = super::continuation::show(ui, panel, &view, &mut state);
        }
        // The old page is still painted during the activation pass. Defer
        // focus until the newly selected report actually declares its controls.
        if !state.between_round {
            state.focus = Some(Focus::Same);
        }
        store(ui.ctx(), state);
        return request;
    }
    // Original arrow or its readable fallback always occupies the fixed title strip.
    let navigation_enabled =
        !state.preparing() && request.is_none() && !matches!(state.phase, Phase::Completed);
    let restore_navigation = navigation_enabled && state.focus == Some(Focus::Back);
    if restore_navigation {
        state.focus = None;
    }
    ui.push_id(
        ("round67-terminal", view.owner.session, view.owner.report),
        |ui| {
            let back = results_panel(
                ui,
                panel,
                navigation_enabled,
                restore_navigation,
                &view.result.summary,
                view.series
                    .and_then(|series| series.rounds().last())
                    .and_then(|round| round.report())
                    .is_some(),
                |ui| {
                    controls::classic_style(ui);
                    let reset = view.restore_focus
                        || state.preparing()
                        || matches!(state.focus, Some(Focus::Retry | Focus::Seed));
                    let reason = disabled_reason(&view, &state);
                    let enabled = reason.is_none()
                        && request.is_none()
                        && !matches!(state.phase, Phase::Completed);
                    let body = |ui: &mut ui::Ui, rect: ui::Rect| {
                        let mut continuation = ui.new_child(
                            ui::UiBuilder::new()
                                .id_salt("results171-continuation")
                                .max_rect(rect),
                        );
                        continuation.set_clip_rect(rect.intersect(ui.clip_rect()));
                        let ui = &mut continuation;
                        // The extension controls share two bounded columns beneath
                        // the compact report. Focus changes no scroll offset.
                        ui.columns(2, |columns| {
                            let left = &mut columns[0];
                            if between_round
                                && button(
                                    left,
                                    &mut state,
                                    Focus::Roster,
                                    "Between-round roster",
                                    !view.resource_busy,
                                )
                                .clicked()
                            {
                                state.cancel_proposal(seed_text, view.completed_seed, view.message);
                                state.between_round = true;
                                state.focus = None;
                            }
                            let original = button(
                                left,
                                &mut state,
                                Focus::Original,
                                "Next round with original seed",
                                enabled,
                            );
                            if original.clicked() {
                                request = state.request(ResultsCommand::ContinueOriginal, frame);
                            }
                            let same = button(
                                left,
                                &mut state,
                                Focus::Same,
                                "Rematch with same seed",
                                enabled && request.is_none(),
                            );
                            if same.clicked() {
                                state.selection = SeedSelection::Reuse;
                                request = state.request(
                                    ResultsCommand::Continue(RematchSeed::ReuseResolved),
                                    frame,
                                );
                            }
                            left.label(format!("Completed seed: {}", view.completed_seed));
                            let can_cancel = proposal_changed
                                || matches!(
                                    state.phase,
                                    Phase::Failed { .. } | Phase::FailedOriginal { .. }
                                );
                            let can_navigate = !state.preparing() && request.is_none();
                            if can_cancel
                                && button(
                                    left,
                                    &mut state,
                                    Focus::Cancel,
                                    "Cancel next round",
                                    can_navigate,
                                )
                                .clicked()
                            {
                                state.cancel_proposal(seed_text, view.completed_seed, view.message);
                            }
                            let right = &mut columns[1];
                            let label = right.label("New rematch seed (decimal)");
                            let seed_id = right.id().with("round67-explicit-seed");
                            let seed = right
                                .add_enabled(
                                    enabled,
                                    ui::TextEdit::singleline(seed_text)
                                        .id(seed_id)
                                        .desired_width(right.available_width().min(280.0))
                                        .char_limit(32),
                                )
                                .labelled_by(label.id);
                            if state.focus == Some(Focus::Seed) && enabled {
                                state.focus = None;
                                seed.request_focus();
                            }
                            if seed.changed() {
                                state.selection = SeedSelection::Explicit;
                            }
                            if button(
                                right,
                                &mut state,
                                Focus::Explicit,
                                "Rematch with this seed",
                                enabled && request.is_none(),
                            )
                            .clicked()
                            {
                                state.selection = SeedSelection::Explicit;
                                match state::explicit_seed(seed_text) {
                                    Ok(seed) => {
                                        request = state.request(
                                            ResultsCommand::Continue(RematchSeed::Explicit(seed)),
                                            frame,
                                        )
                                    }
                                    Err(message) => {
                                        state.phase = Phase::Failed {
                                            attempted: None,
                                            message: message.into(),
                                        };
                                        state.focus = Some(Focus::Seed);
                                    }
                                }
                            }
                            let retry = match &state.phase {
                                Phase::Failed {
                                    attempted: Some(choice),
                                    ..
                                } => Some(ResultsCommand::Continue(*choice)),
                                Phase::FailedOriginal { .. } => {
                                    Some(ResultsCommand::ContinueOriginal)
                                }
                                _ => None,
                            };
                            if let Some(command) = retry
                                && button(
                                    right,
                                    &mut state,
                                    Focus::Retry,
                                    "Retry next round",
                                    enabled && request.is_none(),
                                )
                                .clicked()
                            {
                                request = state.request(command, frame);
                            }
                        });
                        ui.min_rect()
                    };
                    let Some(rect) = report::begin(ui, &view, panel, reset, body) else {
                        return;
                    };
                    // A long error is a bounded, truthful semantic status, not
                    // another row capable of displacing the fixed report.
                    let status_rect = ui::Rect::from_min_max(
                        ui::pos2(rect.left(), (rect.bottom() - 26.0).max(rect.top())),
                        rect.max,
                    );
                    let mut status_ui = ui.new_child(
                        ui::UiBuilder::new()
                            .id_salt("results171-fixed-status")
                            .max_rect(status_rect),
                    );
                    status_ui.set_clip_rect(status_rect.intersect(ui.clip_rect()));
                    if let Phase::Failed { message, .. } | Phase::FailedOriginal { message } =
                        &state.phase
                    {
                        status(&mut status_ui, "Next round was not started", message);
                    } else if !view.message.is_empty()
                        && state.dismissed_owner_message != state::bounded_message(view.message)
                    {
                        status(&mut status_ui, "Results status", view.message);
                    }
                    if let Some(reason) = reason {
                        status(&mut status_ui, "Next round unavailable", reason);
                    }
                },
            );
            if back && request.is_none() {
                request = state.request(ResultsCommand::BackToSetup, frame);
            }
        },
    );
    // Report controls painted later in the switch pass can consume the
    // requested focus. Restore it only after that page has finished drawing.
    if between_round && state.between_round {
        state.focus = Some(Focus::Original);
    }
    store(ui.ctx(), state);
    request
}

fn status(ui: &mut ui::Ui, label: &str, message: &str) {
    ui.push_id((STATE_KEY, label), |ui| {
        let text = ui.add(ui::Label::new(state::bounded_message(message)).truncate());
        ui.ctx().accesskit_node_builder(text.id, |node| {
            node.set_label(label);
            node.set_value(state::bounded_message(message));
            node.set_live(ui::accesskit::Live::Polite);
            node.set_live_atomic();
        });
    });
}
