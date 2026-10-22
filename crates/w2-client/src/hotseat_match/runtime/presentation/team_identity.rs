//! Original label identity belongs to the prepared runtime team, not ST1.
//!
//! worms2 41a2a0 reads actor+134, adds eight, and passes the result to
//! 45b8d0 for the name and health text. 41a460 uses the same base selector.
//! These are font selectors, not recovered RGB values or saved team colours.
//! 40c130 stores the loaded wrapper at graphics+4950[selector]; 40c3b0
//! selects that same wrapper before forwarding text to 42b4a0. The retained
//! 42b150 loader supplies byte RGB triplets, a source-index remap and glyph
//! rows. font_style checks that contract without implementing the glyph ABI.

use crate::hotseat_match::MatchTeam;

mod font_style;
#[cfg(test)]
pub(in crate::hotseat_match) use font_style::synthetic_font_style_bytes;
pub(in crate::hotseat_match) use font_style::{FontInkStyle, MAX_FONT_STYLE_BYTES};

/// Exact 448dc0 registrations, shared with the prepared-resource consumer.
pub(in crate::hotseat_match) fn font_resource(selector: u8) -> Option<&'static str> {
    match selector {
        9 => Some(r"data\fnt\stdred1.fnt"),
        10 => Some(r"data\fnt\stdblu1.fnt"),
        11 => Some(r"data\fnt\stdgrn1.fnt"),
        12 => Some(r"data\fnt\stdyel1.fnt"),
        13 => Some(r"data\fnt\stdppl1.fnt"),
        14 => Some(r"data\fnt\stdcyn1.fnt"),
        15 => Some(r"data\fnt\stdwht1.fnt"),
        _ => None,
    }
}

/// The raw worm-name label bytes, tagged ` (CPU)` for a CPU-controlled team.
pub(super) fn worm_label_name(team: &MatchTeam, raw_worm: u32, cpu: bool) -> Option<Vec<u8>> {
    let mut name = team.worms.get(raw_worm.checked_sub(1)? as usize)?.clone();
    if cpu {
        name.extend_from_slice(b" (CPU)");
    }
    Some(name)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TeamLabelIdentity {
    pub(super) team_number: u8,
    pub(super) text_selector: u8,
}

/// Borrowed original presentation inputs. Flags retain all 32 bits; the tick
/// is interpreted as signed by 41a323 IDIV. This child never advances it.
#[allow(
    dead_code,
    reason = "Retained exact API; the normal host has no original +140 or signed presentation clock"
)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TeamLabelState {
    pub(super) word_13c: u32,
    pub(super) word_140: u32,
    pub(super) tick: i32,
}

/// 448dc0 registers these standard font resource names under selectors 9..15.
/// Identity alone assigns no RGB. The prepared FontInkStyle supplies checked
/// resource colours; multicolour ink does not imply one original foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TeamLabelAppearance {
    pub(super) selector: u8,
    pub(super) font_name: Option<&'static str>,
    pub(super) rgb: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TeamLabelProjection {
    pub(super) name: String,
    pub(super) health: String,
    pub(super) accessible_text: String,
    pub(super) appearance: TeamLabelAppearance,
}

impl TeamLabelIdentity {
    /// The frontend prepares at most six teams, numbered one through six.
    /// Reject unknown actor identities rather than wrapping them into a style.
    pub(super) fn from_raw_team(raw_team: u32) -> Option<Self> {
        if !(1..=6).contains(&raw_team) {
            return None;
        }
        Some(Self {
            team_number: raw_team as u8,
            text_selector: raw_team as u8 + 8,
        })
    }

    /// Exact 41a309..41a329: nonzero +13c, zero +140, and the low bit of
    /// signed shared tick/25 select 15. Signed division truncates toward zero;
    /// neither flag is reduced to its low byte and negative ticks are not
    /// converted to an unsigned clock or Euclidean division.
    #[allow(
        dead_code,
        reason = "Callers need actual original guards/clock; the normal host uses the base projection"
    )]
    pub(super) fn selector_for_state(self, word_13c: u32, word_140: u32, tick: i32) -> u8 {
        if word_13c != 0 && word_140 == 0 && (tick / 25) & 1 != 0 {
            15
        } else {
            self.text_selector
        }
    }

    /// Project the exact configured team and one-based actor worm identity.
    /// A mismatched team or invalid worm cannot borrow another name. App IDs,
    /// selection slots, ST1 indices and speech tokens have no role here.
    #[allow(
        dead_code,
        reason = "Callers need actual original guards/clock; the normal host uses the base projection"
    )]
    pub(super) fn project_label(
        self,
        team: &MatchTeam,
        raw_worm: u32,
        health: i32,
        state: TeamLabelState,
    ) -> Option<TeamLabelProjection> {
        let selector = self.selector_for_state(state.word_13c, state.word_140, state.tick);
        self.project_with_selector(team, raw_worm, health, selector)
    }

    /// The normal host does not own original +140 or the signed shared clock.
    /// Select the base appearance explicitly without fabricating either input.
    /// Validation and text are identical to the exact-state projection.
    pub(super) fn project_base_label(
        self,
        team: &MatchTeam,
        raw_worm: u32,
        health: i32,
    ) -> Option<TeamLabelProjection> {
        self.project_with_selector(team, raw_worm, health, self.text_selector)
    }

    fn project_with_selector(
        self,
        team: &MatchTeam,
        raw_worm: u32,
        health: i32,
        selector: u8,
    ) -> Option<TeamLabelProjection> {
        if Self::from_raw_team(u32::from(team.raw_team))? != self {
            return None;
        }
        let worm = usize::try_from(raw_worm.checked_sub(1)?).ok()?;
        let worm_name = crate::team_library::display_narrow(team.worms.get(worm)?);
        let team_name = crate::team_library::display_narrow(&team.name);
        Some(TeamLabelProjection {
            name: format!(
                "{team_name} · {worm_name} (T{} W{raw_worm})",
                self.team_number
            ),
            health: health.to_string(),
            accessible_text: format!(
                "Team {}: {team_name}; worm {raw_worm}: {worm_name}; health {health}",
                self.team_number
            ),
            appearance: TeamLabelAppearance {
                selector,
                font_name: font_resource(selector),
                rgb: None,
            },
        })
    }
}
