use super::SpecialId;

/// Original403b50. The negative sentinel belongs to the crate's separate
/// special-pool grammar and can never become a physical weapon selector.
pub const fn is_special_category(raw: i32) -> bool {
    raw == -1 || SpecialId::from_raw(raw as u32).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialPoolEntry {
    Sentinel,
    Weapon(SpecialId),
}

/// The scoped constructor441e36/crate43c29d gate. `terrain_scalar` is the
/// complete stored LND word16/context9dbc, not a guessed cavern/menu flag.
/// The constructor scans positive IDs1..48; the crate additionally inserts-1.
/// This does not grant inventory, infer spawn quantity or model a menu policy.
pub const fn special_pool_entry(
    raw: i32,
    terrain_scalar: u32,
    descriptor_4c: u32,
) -> Option<SpecialPoolEntry> {
    if raw == -1 {
        return Some(SpecialPoolEntry::Sentinel);
    }
    match SpecialId::from_raw(raw as u32) {
        Some(id) if terrain_scalar == 0 || descriptor_4c != 0 => Some(SpecialPoolEntry::Weapon(id)),
        _ => None,
    }
}
