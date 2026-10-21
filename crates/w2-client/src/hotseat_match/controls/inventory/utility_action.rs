//! Class4 Skip/Surrender actions over the current normal actor transaction.
//!
//! The host borrows the existing control, services, journal and turn owners.
//! There is no utility countdown, stock table, command queue or random stream.
use super::super::super::engine::inventory_actions::NormalUtilityContext;
use w2_formats::{
    game_weapon_dispatch::GameWeaponId,
    game_weapon_settings::{GameWeaponSettings, WeaponSettingTarget},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum UtilityAction {
    Skip,
    Surrender,
}

impl UtilityAction {
    pub const fn from_physical(physical: u32) -> Option<Self> {
        match physical {
            45 => Some(Self::Skip),
            46 => Some(Self::Surrender),
            _ => None,
        }
    }
    pub const fn physical(self) -> u32 {
        match self {
            Self::Skip => 45,
            Self::Surrender => 46,
        }
    }
    pub const fn subkind(self) -> u32 {
        match self {
            Self::Skip => 14,
            Self::Surrender => 13,
        }
    }
    pub const fn aim_resource(self) -> u32 {
        match self {
            Self::Skip => 0x11d,
            Self::Surrender => 0x10f,
        }
    }
    pub const fn draw_resource(self) -> u32 {
        match self {
            Self::Skip => 0x11a,
            Self::Surrender => 0x10c,
        }
    }
    pub const fn event(self) -> u32 {
        match self {
            Self::Skip => 0x409,
            Self::Surrender => 0x40a,
        }
    }
}

///416080 adds the full third word to the actual selected worm's retained
///accounting cell.425060's Skip branch passes7; it is not a boolean marker,
///damage, stock adjustment or assignment to7. The host owns the sole cell.
pub(in crate::hotseat_match) fn record_skip(cell: &mut u32) {
    *cell = cell.wrapping_add(7);
}

// Original4496e0 selected registration rows, all flags0, through the accepted
// common SPR prefix/loader. Synthetic fixtures use these same identities.
const UTILITY_SPRITES: [(u32, &str); 4] = [
    (268, r"data\spr\wsurlnk.spr"),
    (271, r"data\spr\wsurndr.spr"),
    (282, r"data\spr\wskplnk.spr"),
    (285, r"data\spr\wskipgo.spr"),
];

///416 uses wrappedSUB+999, then SIGNED division by1000. Negative or wrapped
///inputs are not clamped or treated as an unsigned ceiling. The caller borrows
///the sole manager cell and actual413/416 stamps.
pub(in crate::hotseat_match) fn record_elapsed(cell: &mut u32, started: u32, ended: u32) {
    let seconds = (ended.wrapping_sub(started).wrapping_add(999) as i32) / 1000;
    *cell = cell.wrapping_add(seconds as u32);
}

///The actual checked action resources, shared by Start and owned fixtures.
pub(in crate::hotseat_match) fn sprite_bindings() -> Result<&'static [(u32, &'static str)], String>
{
    Ok(&UTILITY_SPRITES)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct UtilitySettings {
    pub action: UtilityAction,
    pub actions: i32,
    pub retirement_ms: i32,
}

pub(in crate::hotseat_match) fn prepare(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<UtilitySettings, String> {
    let action = UtilityAction::from_physical(id.value())
        .ok_or("The selected physical weapon is not Skip or Surrender.")?;
    if settings.discriminators(id) != [4, action.subkind(), 0] {
        return Err("The selected utility needs its checked original class4 descriptor.".into());
    }
    let word = |offset, fallback| {
        settings
            .value(WeaponSettingTarget::Descriptor {
                selector: id.value() as u8,
                offset,
            })
            .unwrap_or(fallback)
    };
    let actions = word(0x50, 1) as i32;
    if actions < 1 {
        return Err("The selected utility needs a positive action limit.".into());
    }
    Ok(UtilitySettings {
        action,
        actions,
        retirement_ms: word(0x58, u32::MAX) as i32,
    })
}

///423490 guards and its class4/13,14 branch. These utilities enter69 directly,
///without a charge release, class1 voice draw or invented projectile packet.
pub(in crate::hotseat_match) fn begin(
    host: &mut NormalUtilityContext<'_, '_>,
    settings: UtilitySettings,
) -> Result<bool, String> {
    if host.selected() != settings.action.physical()
        || host.input_enabled() == 0
        || host.roster_guard() != 0
        || !matches!(host.mode(), 0x65..=0x67)
    {
        return Ok(false);
    }
    host.begin_common(settings)?;
    //420580 writes278=1 before selecting the actual4238f0 provider. The host
    //enter operation owns that provider/phase and the single retained counter.
    host.enter(0x69)?;
    Ok(true)
}

/// Called at the existing actor visit after its ONE common prefix. Utilities
///13/14 have no provider-phase gate in420830. Compare the OLD signed counter
///with zero; a synchronous409/40a transition must survive the subsequent reread.
pub(in crate::hotseat_match) fn control(
    host: &mut NormalUtilityContext<'_, '_>,
    settings: UtilitySettings,
) -> Result<bool, String> {
    match host.mode() {
        0x69 => {
            let previous = host.counter();
            host.set_counter(previous.wrapping_sub(1));
            if previous == 0 {
                host.dispatch(settings)?;
                if host.mode() == 0x69 {
                    host.enter(0x6a)?;
                }
            }
            Ok(true)
        }
        0x6a => {
            //420a90 sets278=0 for these subkinds.420c80 has no provider-phase
            //gate for13/14 and reads the SAME retained2a0 at old counter zero.
            let previous = host.counter();
            host.set_counter(previous.wrapping_sub(1));
            if previous == 0 {
                host.enter(if host.retained_herd() != 0 {
                    0x65
                } else {
                    0x6b
                })?;
            }
            Ok(true)
        }
        0x6b => {
            host.finish()?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

///Exact class4 branches of425060. Skip enters65 before409, then records7;
///Surrender sends40a directly. Both retain the common prefix/final boundary.
///Neither helper spends stock: existing424/425/interruption owns that once.
pub(in crate::hotseat_match) fn factory(
    host: &mut NormalUtilityContext<'_, '_>,
    settings: UtilitySettings,
) -> Result<(), String> {
    host.factory_prefix()?;
    if settings.action == UtilityAction::Skip {
        host.enter(0x65)?;
    }
    host.team_event(settings.action.event())?;
    if settings.action == UtilityAction::Skip {
        host.skip_marker()?;
    }
    host.factory_suffix()
}
