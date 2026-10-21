//! Cached4496e0 initializer rows used by41f7f0's live-strength draw packet.
//! These are filename lookup facts, not copied sprite bytes or a new loader.

/// Resource600-(strength*4>>16), for the live1..65535 strength domain.
/// The common resource owner applies its existing size/decode/fallback policy.
pub(in crate::hotseat_match) const FLAME_SPRITES: [(u32, &str); 4] = [
    (0x255, r"data\spr\petrol2.spr"),
    (0x256, r"data\spr\petrol3.spr"),
    (0x257, r"data\spr\petrol4.spr"),
    (0x258, r"data\spr\petrol5.spr"),
];

/// Cached42cde0 descriptor37+94 ->1ed;4238f0 class1/subtype2 maps1ed
/// to c7;420060 maps c7 to the ca draw link. These are distinct from
/// physical5's1e2 ->8d/a6. The common resources::PETROL_SPRITES owns the
/// exact released4496e0 filename rows (ca wpbmlnk, c7 wthrpbm; both flags0).
pub(in crate::hotseat_match) const PETROL_DRAW_POSE: u32 = 0xca;
pub(in crate::hotseat_match) const PETROL_AIM_POSE: u32 = 0xc7;
