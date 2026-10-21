//!Theme-independent HUD roles from complete448bb0 and45bf40.
//!These are RGB values passed to the original interner, not numeric device
//!palette slots. The font and IMG palettes keep their own source identities.
use w2_ui::Color32;

pub(super) const BACKGROUND: Color32 = Color32::from_rgb(0, 0, 0);
pub(super) const BORDER: Color32 = Color32::from_rgb(157, 157, 157);
pub(super) const HIGHLIGHT: Color32 = Color32::from_rgb(255, 255, 255);

///427e70 passes raw team1..6 to45bf40 for an ordinary bar. The same
///physical identity selects name face team+8; setup order is not a colour.
pub(super) fn team(raw_team: u8) -> Option<Color32> {
    let rgb = match raw_team {
        1 => [255, 128, 128],
        2 => [128, 128, 255],
        3 => [128, 255, 128],
        4 => [255, 255, 128],
        5 => [255, 128, 255],
        6 => [128, 255, 255],
        _ => return None,
    };
    Some(Color32::from_rgb(rgb[0], rgb[1], rgb[2]))
}
