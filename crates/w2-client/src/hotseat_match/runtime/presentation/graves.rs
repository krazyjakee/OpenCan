//! Original sprite packets for the committed physical graves.

///Exact42c435 ordinary sprite packet from the SAME committed grave cells.
///134 is blast damage,150 is team and154 is facing; none is an age counter.
pub(super) fn render_words(grave: &w2_sim::hotseat_match::Grave, rank: u32) -> [i32; 6] {
    let base: u32 = if grave.damage > 60 {
        0x24a
    } else if grave.damage > 30 {
        0x244
    } else {
        0x23e
    };
    let resource = base.wrapping_add(grave.team) ^ if grave.facing > 0 { 0x40000 } else { 0 };
    [
        0x110000_u32.wrapping_add(rank) as i32,
        grave.body.position.x,
        grave.body.position.y,
        0,
        resource as i32,
        grave.phase,
    ]
}
