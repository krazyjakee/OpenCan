//! Recovered actor selection principal. Every argument borrows the existing
//! controls/actor owner; no profile list, stock, clock or RNG is retained here.
use super::super::AnimalActorCells;
use w2_sim::worm_movement::{MovementSessionError, PreparedControl};

///407420's activation412 and a human454680 menu result use the same actor
///principal. Only the human menu filters delay; activation must ignore it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum SelectionEntry {
    Human,
    ///457c10 sends412 directly; it never invokes the human454680 delay menu.
    Cpu,
    Activation,
}

///Team412 remembers the physical selector only when current descriptor48 is
///nonzero. The actor can still select a48-zero weapon without replacing that
///worm's remembered selector. Stock remains the sole shared signed cell.
pub(in crate::hotseat_match) fn remember(
    memory: &mut Option<w2_formats::game_weapon_dispatch::GameWeaponId>,
    id: w2_formats::game_weapon_dispatch::GameWeaponId,
    stock: i32,
    descriptor_48: u32,
) {
    if id.index() != 0 && stock != 0 && descriptor_48 != 0 {
        *memory = Some(id);
    }
}

///422ae0 checks these actual words before writing selected168 or its stock
///snapshot. In particular258 is SIGNED, while the other guards test all bits.
pub(in crate::hotseat_match) fn principal_admitted(actor: &PreparedControl, uses_258: i32) -> bool {
    actor.words().body.contact.landing.entry.word_22c == 0
        && actor.tools().roster_f00 == 0
        && uses_258 <= 0
        && actor.tools().word_140 == 0
}

///415ad0's only effect: inventory[1336*team-4]=worm. Zero clears the same
///team's retained word in416; no current-worm alias or roster search occurs.
pub(in crate::hotseat_match) fn retain_active_worm(
    active: &mut [u32],
    team: u32,
    worm: u32,
) -> Result<(), MovementSessionError> {
    let index = team
        .checked_sub(1)
        .filter(|team| (*team as usize) < active.len().min(6))
        .ok_or(MovementSessionError::Bounds("inventory active team"))? as usize;
    if worm > 8 {
        return Err(MovementSessionError::Bounds("inventory active worm"));
    }
    active[index] = worm;
    Ok(())
}

///The caller supplies the checked descriptor50. The separate THIRD403db0
///quantity flag is not inferred from a physical name or template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct SelectionDescriptor {
    pub physical: u32,
    pub action_limit: i32,
    pub bounded_quantity: bool,
}

///403db0's third output over the49 checked42cde0 descriptors. The class
///jump tables and4040d0 helper establish these numeric identities. None of
///the359 GAME setting overrides changes their quantity-classifier operands.
pub(in crate::hotseat_match) const fn bounded_quantity(
    id: w2_formats::game_weapon_dispatch::GameWeaponId,
) -> bool {
    matches!(id.value(), 2 | 4 | 8 | 22 | 27 | 32 | 36 | 44 | 48)
}

///The admitted422ae0 write order. Stock0 is retained as0; every negative
///unlimited value is retained verbatim and does not cap the actor298 choice.
///The profile index/presence remains the caller's existing selection authority.
pub(in crate::hotseat_match) fn retain_principal(
    cells: &mut AnimalActorCells,
    selected_stock: &mut i32,
    aim_lock: &mut i32,
    stock: i32,
    descriptor: SelectionDescriptor,
) {
    cells.selected_168 = descriptor.physical;
    *selected_stock = stock;
    *aim_lock = 0;
    cells.limit_25c = descriptor.action_limit;
    retain_quantity(cells, stock, descriptor.bounded_quantity);
}

///422ae0 caps only positive finite stock. Zero and every negative full word
///retain the actor's existing quantity; there is no cast to an ammo byte.
fn retain_quantity(cells: &mut AnimalActorCells, stock: i32, bounded: bool) {
    if bounded && stock > 0 && cells.quantity_298 > stock {
        cells.quantity_298 = stock;
    }
}
