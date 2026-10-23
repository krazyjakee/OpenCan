//! Cached423490 class2 admission,424090 direction and425520 herd continuation.
//! These leaves run in the existing actor visit. No clock, inventory, actor
//! record or projectile registry is retained by this module.

use super::AnimalId;
use crate::ground_step::GroundPosition;
use crate::hotseat_match::phase_vector;
use crate::launch_record::{LaunchRecordInput, launch_record_words};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalLaunchAdmission {
    pub charge: i32,
    pub ordinal: i32,
    pub quantity: i32,
}

/// The normal owner supplies an already admitted positive selected quantity
/// from actor298, not WEP NumberOfShots. Class2/mode2 skips the class1 charging
/// voice draw and goes straight to69 with descriptor74's fixed power.
pub const fn animal_launch_admission(
    id: AnimalId,
    fixed_power_percent: i32,
    selected_quantity: i32,
) -> Option<AnimalLaunchAdmission> {
    if matches!(id, AnimalId::ConfusedSheepStrike) {
        return None;
    }
    Some(AnimalLaunchAdmission {
        charge: fixed_power_percent.wrapping_shl(16) / 100,
        ordinal: 1,
        quantity: if matches!(id, AnimalId::MadCow | AnimalId::ClonedSheep) {
            selected_quantity
        } else {
            1
        },
    })
}

/// Original424090's class2 branch uses a fixed facing-qualified phase and
/// consumes no1138 draw. Position is the actor's actual pose, without the
/// class1 muzzle displacement. All numeric packet conversions stay shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalLaunchInput {
    pub id: AnimalId,
    pub position: GroundPosition,
    pub facing: i32,
    pub charge: i32,
    pub identity: [u32; 2],
    pub auxiliary: [u32; 2],
    pub fuse_choice: i32,
    pub bounce_choice: i32,
}

pub fn animal_launch_packet(input: AnimalLaunchInput) -> Option<[u32; 11]> {
    let AnimalLaunchInput {
        id,
        position,
        facing,
        charge,
        identity,
        auxiliary,
        fuse_choice,
        bounce_choice,
    } = input;
    if matches!(id, AnimalId::ConfusedSheepStrike) {
        return None;
    }
    let phase = if facing < 0 { 0x13334 / 2 } else { 0xcccc / 2 };
    let mut direction = phase_vector(phase as u16);
    direction.y = direction.y.wrapping_neg();
    Some(launch_record_words(LaunchRecordInput {
        position,
        velocity: direction,
        descriptor_class: 2,
        descriptor_subtype: 2,
        descriptor_kind: id.dispatch()[1],
        actor_21c: charge,
        identity,
        auxiliary,
        selector_290: fuse_choice,
        selector_294: bounce_choice,
    }))
}

/// Actual4334a0's physical39 payload packet. The carrier owns scheduling and
/// registration; it supplies its retained original packet and current pose.
/// No RNG or next-ordinal mutation occurs before the common constructor.
pub const fn confused_sheep_packet(
    mut parent: [u32; 11],
    position: GroundPosition,
    horizontal_percent: i32,
) -> [u32; 11] {
    parent[2] = position.x as u32;
    parent[3] = position.y as u32;
    parent[4] = horizontal_percent
        .wrapping_mul(parent[4] as i32)
        .wrapping_div(25) as u32;
    parent[5] = 0;
    parent[8] = 0;
    parent
}

/// TEAM407e67's424 arm (case14) after it sets the pending8c debit: packet
/// word6 is423b70's `2a0!=0` herd flag and word4 the ordinal264. A herd member
/// past the first immediately takes415cc0(team, TEAM98, -1); the final425
/// (4095f0) still settles the pending word once. A herd of N therefore spends
/// N, while the initial ordinal1 packet (2a0 not yet retained) spends only the
/// shared pending debit, like every non-herd launch.
pub const fn herd_member_debits_stock(retained_herd: u32, ordinal: i32) -> bool {
    retained_herd != 0 && ordinal > 1
}

/// A borrowed value of the actual actor2a0/29c/2a4 fields. The normal adapter
/// reads/writes those fields at each call; this is not another actor owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalHerdWords {
    pub total: i32,
    pub next_ordinal: i32,
    pub delay_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimalHerdEffect {
    None,
    Launch { ordinal: i32, total: i32 },
    Finish,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalHerdStep {
    pub words: AnimalHerdWords,
    pub effect: AnimalHerdEffect,
}

/// Original41d3c0 calls425520 after424330/421c90. A launch callback must run
/// synchronously after storing these returned words. Only AFTER it returns,
/// increment the actual actor29c, rereading it if callbacks changed the actor.
/// This preserves constructor/damage/retirement chronology and tick rollback.
pub const fn advance_animal_herd(mut words: AnimalHerdWords) -> AnimalHerdStep {
    let mut effect = AnimalHerdEffect::None;
    if words.total != 0 {
        words.delay_ms = words.delay_ms.wrapping_sub(20);
        if words.delay_ms < 1 {
            words.delay_ms = 500;
            if words.total < words.next_ordinal {
                words.total = 0;
                words.next_ordinal = 0;
                effect = AnimalHerdEffect::Finish;
            } else {
                effect = AnimalHerdEffect::Launch {
                    ordinal: words.next_ordinal,
                    total: words.total,
                };
            }
        }
    }
    AnimalHerdStep { words, effect }
}
