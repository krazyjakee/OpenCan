//! Compact read-only palette over the normal runtime's unchanged inventory.
use super::super::hotseat::{HotseatAction, HotseatHud, HotseatRuntime};
use w2_ui as ui;

mod compact;
mod paint;
mod text;

#[derive(Clone)]
struct CachedIcon {
    digest: [u8; 32],
    texture: ui::TextureHandle,
}

pub(in crate::desktop) fn weapon_palette_panel_at(
    viewport: ui::Rect,
    hud: &HotseatHud,
    fraction: i32,
) -> ui::Rect {
    let rows = compact::rows(hud.weapons.iter().map(|weapon| weapon.id.value()));
    compact::Layout::at_fraction(viewport, rows.len(), fraction).panel
}

///One bounded current-frame fallback notice for the existing modern status
///consumer. Never add diagnostic rows to the original palette canvas.
pub(in crate::desktop) fn weapon_palette_diagnostic(ctx: &ui::Context) -> Option<String> {
    text::diagnostic(ctx)
}

pub(in crate::desktop) fn weapon_palette(
    ui: &mut ui::Ui,
    hud: &HotseatHud,
    runtime: Option<&dyn HotseatRuntime>,
) -> Option<HotseatAction> {
    weapon_palette_at(ui, hud, runtime, 0x10000)
}

pub(in crate::desktop) fn weapon_palette_at(
    ui: &mut ui::Ui,
    hud: &HotseatHud,
    runtime: Option<&dyn HotseatRuntime>,
    fraction: i32,
) -> Option<HotseatAction> {
    let viewport = ui.ctx().content_rect();
    text::begin_frame(ui.ctx());
    //An enclosing modern action list cannot clip the original canvas or add
    //scroll ancestors to its native keyboard focus responses. Retain the
    //caller's native layer/disabled policy and the same stable palette ID.
    let id = ui.make_persistent_id("match-weapon-palette");
    let mut palette_ui = ui::Ui::new(
        ui.ctx().clone(),
        id,
        ui::UiBuilder::new()
            .max_rect(weapon_palette_panel_at(viewport, hud, fraction))
            .layer_id(ui.layer_id()),
    );
    palette_ui.set_enabled(ui.is_enabled());
    palette_ui.set_clip_rect(viewport);
    paint::paint_palette_at(
        &mut palette_ui,
        viewport,
        hud,
        runtime,
        fraction,
        |painter, rect, caption, role, scale| {
            text::paint_prepared_text(runtime, painter, rect, caption, role, scale);
        },
    )
}
