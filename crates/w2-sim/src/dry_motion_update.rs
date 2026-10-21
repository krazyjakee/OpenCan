//! Explicit dry/free single-update composition from original `0x4509f0`.
//!
//! Callers supply every actor/registry word and own contact storage, exclusions
//! and entry services. This selected profile supplies no force defaults, live
//! state initialization, RNG, event scheduling or automatic update cadence.
//! Side contacts return a continuation after the completed sweep.

use core::fmt;

use crate::angular_motion::{AngularMotionInput, angular_motion_words};
use crate::fixed_word::{FixedDivError, fixed_mul};
use crate::ground_step::GroundPosition;
use crate::motion_forces::{MotionForceParameters, motion_forces};
use crate::motion_step::{MotionStepError, MotionVelocity, ballistic_motion_step};
use crate::motion_tail::{MotionTailStep, motion_tail};
use crate::water_motion::{WaterMotionInput, WaterMotionProfile, water_motion};
use crate::worm_contact::{WormContactError, WormContactOutcome, WormContactWords, worm_contact};
use crate::worm_landing::WormLandingServices;

const ONE: u32 = 0x1_0000;
const VELOCITY_LIMIT: i32 = 0x20_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DryMotionWords {
    pub contact: WormContactWords,
    pub word_84: u32,
    pub word_90: u32,
    pub word_98: i32,
    pub word_a4: i32,
    pub word_a8: i32,
    pub word_7c: u32,
    pub word_128: u32,
    pub word_f8: u32,
    pub word_fc: u32,
    pub word_100: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DryMotionRegistryWords {
    pub word_330: i32,
    /// Raw signed registry +0x334; no waterline default is supplied.
    pub waterline_334: i32,
    pub word_338: i32,
    pub word_33c: i32,
    pub slot_index: i32,
    pub accepted_counter_268: u32,
    pub context_9d1d: u8,
}

/// Contact providers observe live actor words at each original query boundary.
///
/// The provider owns bounded exclusions/cache lifecycle and respects the raw
/// +0x128 source and +0x7c mask words. Returned contacts must identify distinct
/// bodies whose +0x28 method returns zero. Other contacted-body profiles are
/// outside this composition. Queries never commit actor coordinates themselves.
pub trait DryMotionServices: WormLandingServices {
    type Contact: Copy;

    fn prepare_contacts(&mut self, actor: &DryMotionWords) -> Result<(), Self::Error>;
    fn query_contact(
        &mut self,
        actor: &DryMotionWords,
        requested: GroundPosition,
    ) -> Result<Option<Self::Contact>, Self::Error>;

    /// Infallible read of caller-owned contacted-body storage, not a new
    /// original virtual service request. That storage remains stable through
    /// landing/entry requests until explicitly written below.
    fn contact_velocity(&self, contact: Self::Contact) -> MotionVelocity;
    /// Infallible local storage write after a completed base response. It must
    /// not introduce callbacks or other effects. Hard landing never writes it.
    fn set_contact_velocity(&mut self, contact: Self::Contact, velocity: MotionVelocity);
    /// The sweep's returned contact, announced before its response so the
    /// contacted body's own handler can be consulted. Defaults to nothing.
    fn select_contact(&mut self, _contact: Self::Contact) {}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DryMotionSkip {
    Disabled,
    Held,
    Sleeping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DryMotionProgress {
    pub sweeps: u8,
    pub responses: u8,
    /// Unconsumed fraction after at most two sweeps; it may remain nonzero.
    pub remaining: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DryMotionOutcome<T> {
    Skipped(DryMotionSkip),
    Updated(DryMotionProgress),
    /// Pose/time from the sweep are committed, but response, angular and tail
    /// work have not run. The caller must resume an independently supported
    /// response or retain this diagnostic, without substituting static math.
    UnsupportedContact {
        contact: T,
        raw_edge: u32,
        progress: DryMotionProgress,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DryMotionError<E> {
    UnsupportedWord {
        offset: u16,
        word: u32,
    },
    UnsupportedWaterProfile {
        mask: u32,
        position_y: i32,
        waterline: i32,
    },
    MissingContactEdge,
    Service(E),
    Sweep(MotionStepError<E>),
    Contact(WormContactError<E>),
    MovementContact(crate::movement_contact::MovementContactError<E>),
    Angular(FixedDivError),
}

impl<E> From<E> for DryMotionError<E> {
    fn from(error: E) -> Self {
        Self::Service(error)
    }
}
impl<E: fmt::Display> fmt::Display for DryMotionError<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedWord { offset, word } => {
                write!(
                    formatter,
                    "unsupported dry motion word +{offset:#x}: {word:#x}"
                )
            }
            Self::UnsupportedWaterProfile {
                mask,
                position_y,
                waterline,
            } => write!(
                formatter,
                "unsupported wet motion profile: mask {mask:#x}, Y {position_y}, line {waterline}"
            ),
            Self::MissingContactEdge => formatter.write_str("motion contact has no edge word"),
            Self::Service(error) => write!(formatter, "dry motion service: {error}"),
            Self::Sweep(error) => write!(formatter, "dry motion sweep: {error}"),
            Self::Contact(error) => write!(formatter, "dry motion contact: {error}"),
            Self::MovementContact(error) => write!(formatter, "movement contact: {error}"),
            Self::Angular(error) => write!(formatter, "dry motion angular words: {error}"),
        }
    }
}

impl<E: core::error::Error + 'static> core::error::Error for DryMotionError<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match self {
            Self::Service(error) => Some(error),
            Self::Sweep(error) => Some(error),
            Self::Contact(error) => Some(error),
            Self::MovementContact(error) => Some(error),
            Self::Angular(error) => Some(error),
            _ => None,
        }
    }
}

/// Execute one supplied dry/free update, with no inferred initialization.
///
/// Upfront guards require mode 0x7b, response word 1 and zero 104/2a0/f8. The
/// mask's 0x400000 bit must be clear, or initial signed (Y>>16) must be at most
/// the supplied raw registry 334. These select the no-op 450700 path and avoid its
/// surrounding +0x38 notification. Disabled/held filters then run. Sleep wakes
/// on signed remainder zero of wrapping (330+slot)/13, or the bound five-word
/// predicate, before preparation and clearing f8/fc/100.
///
/// Force callbacks observe DC after its vertical addition on the horizontal
/// query. Sweeps commit pose directly, without a position-acceptance request or
/// clearing f4. At most two sweeps/responses run; only mode-0x7b edge-3 response
/// is completed. A hard landing may enter 0x77 within this same local update.
/// Angular work uses actual post-response velocity, then live X/Y are clamped
/// before the tail support query. Errors retain preceding writes and provider
/// effects; leaf defensive bounds/fault diagnostics remain explicit.
pub fn dry_motion_update<S: DryMotionServices>(
    actor: &mut DryMotionWords,
    registry: DryMotionRegistryWords,
    services: &mut S,
) -> Result<DryMotionOutcome<S::Contact>, DryMotionError<S::Error>> {
    dry_motion_update_inner(
        actor,
        registry,
        services,
        false,
        None,
        None,
        |words, edge, registry, service| {
            let outcome = worm_contact(
                &mut words.contact,
                edge,
                registry.context_9d1d,
                registry.accepted_counter_268,
                service,
            )
            .map_err(DryMotionError::Contact)?;
            Ok(outcome == WormContactOutcome::Reflected)
        },
    )
}

/// Shared original body kernel for the enclosing ordinary movement owner.
/// Modes65/66/75/76/77/7b are admitted with their exact entry response words.
/// The enclosing owner routes contact using complete current actor/control and
/// provider storage. Legacy public profiles retain their original admission.
/// The enclosing match opts into the recovered450700 branch with `water`
/// (explicit constructor words and its actual +38/+3c notification consumer)
/// and lends attached storage with `attached`; this is the same body kernel.
pub(crate) fn motion_update_routed<S: DryMotionServices>(
    actor: &mut DryMotionWords,
    registry: DryMotionRegistryWords,
    services: &mut S,
    water: Option<WetMotionRoute<S>>,
    attached: Option<AttachedMotionRoute<S>>,
    response: impl FnMut(
        &mut DryMotionWords,
        u32,
        &DryMotionRegistryWords,
        &mut S,
    ) -> Result<bool, DryMotionError<S::Error>>,
) -> Result<DryMotionOutcome<S::Contact>, DryMotionError<S::Error>> {
    dry_motion_update_inner(actor, registry, services, true, water, attached, response)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaterMotionEvent {
    Skipped,
    Changed,
}

pub(crate) struct WetMotionRoute<S: DryMotionServices> {
    pub profile: WaterMotionProfile,
    pub notify: fn(WaterMotionEvent, &mut DryMotionWords, &mut S) -> Result<(), S::Error>,
}

///The existing prepared owner lends its retained104/130 storage for one
///attached sweep and virtual30 receiver. The same water/clamp/support tail
///continues here; this route is not another physical update or registry.
type AttachedSweep<S, C, E> = fn(&mut DryMotionWords, &mut u32, &mut S) -> Result<Option<C>, E>;
type AttachedContact<S, C, E> = fn(&mut DryMotionWords, C, &mut S) -> Result<(), E>;

pub(crate) struct AttachedMotionRoute<S: DryMotionServices> {
    pub coefficient_c0: fn(&S) -> Result<i32, S::Error>,
    pub sweep: AttachedSweep<S, S::Contact, S::Error>,
    pub contact: AttachedContact<S, S::Contact, S::Error>,
    pub finish: fn(&mut DryMotionWords, &mut S) -> Result<(), S::Error>,
}

fn dry_motion_update_inner<S: DryMotionServices>(
    actor: &mut DryMotionWords,
    registry: DryMotionRegistryWords,
    services: &mut S,
    routed: bool,
    water: Option<WetMotionRoute<S>>,
    attached: Option<AttachedMotionRoute<S>>,
    mut response: impl FnMut(
        &mut DryMotionWords,
        u32,
        &DryMotionRegistryWords,
        &mut S,
    ) -> Result<bool, DryMotionError<S::Error>>,
) -> Result<DryMotionOutcome<S::Contact>, DryMotionError<S::Error>> {
    let mode = actor.contact.landing.entry.word_8c;
    let expected_mode = if routed
        && matches!(
            mode,
            0x65..=0x7e | 0x81..=0x83
        ) {
        mode
    } else {
        0x7b
    };
    let expected_response = if routed && mode == 0x76 { 0 } else { 1 };
    for (offset, word, expected) in [
        (0x8c, mode, expected_mode),
        (0x88, actor.contact.response_word_88, expected_response),
        (
            0x104,
            actor.contact.landing.entry.word_104,
            if attached.is_some() {
                actor.contact.landing.entry.word_104
            } else {
                0
            },
        ),
        (
            0x2a0,
            actor.contact.landing.entry.word_2a0,
            if routed {
                actor.contact.landing.entry.word_2a0
            } else {
                0
            },
        ),
        (
            0xf8,
            actor.word_f8,
            if water.is_some() { actor.word_f8 } else { 0 },
        ),
    ] {
        if word != expected {
            return Err(DryMotionError::UnsupportedWord { offset, word });
        }
    }
    if water.is_none()
        && actor.word_7c & 0x40_0000 != 0
        && (actor.contact.landing.position.y >> 16) > registry.waterline_334
    {
        return Err(DryMotionError::UnsupportedWaterProfile {
            mask: actor.word_7c,
            position_y: actor.contact.landing.position.y,
            waterline: registry.waterline_334,
        });
    }
    if actor.word_84 == 0 {
        return Ok(DryMotionOutcome::Skipped(DryMotionSkip::Disabled));
    }
    if actor.word_90 != 0 {
        return Ok(DryMotionOutcome::Skipped(DryMotionSkip::Held));
    }
    if registry.word_330.wrapping_add(registry.slot_index) % 13 == 0 || active_predicate(actor) {
        actor.contact.landing.wake_f4 = 0;
    }
    if actor.contact.landing.wake_f4 != 0 {
        return Ok(DryMotionOutcome::Skipped(DryMotionSkip::Sleeping));
    }
    services.prepare_contacts(actor)?;
    let previous_wet = actor.word_f8;
    actor.word_f8 = 0;
    actor.word_fc = 0;
    actor.word_100 = 0;

    if let Some(route) = &water {
        let result = water_motion(
            WaterMotionInput {
                position: actor.contact.landing.position,
                velocity: velocity(actor),
                mask: actor.word_7c,
                previous_wet,
                waterline: registry.waterline_334,
                vertical_force: registry.word_338,
                profile: route.profile,
            },
            |position| {
                services
                    .query_contact(actor, position)
                    .map(|hit| hit.is_some())
            },
        )?;
        actor.contact.landing.position = result.position;
        set_velocity(actor, result.velocity);
        actor.word_f8 = result.wet;
        if result.skipped {
            (route.notify)(WaterMotionEvent::Skipped, actor, services)?;
        }
    }
    if actor.word_f8 == 0 && actor.contact.landing.entry.word_104 != 0 && attached.is_some() {
        let gravity = fixed_mul(registry.word_338, actor.word_a8);
        if gravity != 0 {
            actor.word_100 = 1;
            actor.contact.landing.entry.velocity_y =
                actor.contact.landing.entry.velocity_y.wrapping_add(gravity);
        }
    } else if actor.word_f8 == 0 {
        let position = actor.contact.landing.position;
        let initial_velocity = velocity(actor);
        let parameters = MotionForceParameters {
            vertical: registry.word_338,
            horizontal: registry.word_33c,
            vertical_scale: actor.word_a8,
            horizontal_scale: actor.word_a4,
            velocity_scale: actor.contact.landing.entry.word_a0 as i32,
        };
        // This bridge exposes the original intermediate DC store through the
        // existing pure force leaf, whose numeric output is returned after queries.
        let vertical = fixed_mul(parameters.vertical, parameters.vertical_scale);
        let support_first = initial_velocity.x == 0 && initial_velocity.y == 0;
        let mut force_queries = 0;
        let forced = motion_forces(
            position,
            initial_velocity,
            actor.word_100,
            parameters,
            |x, y| {
                if !support_first || force_queries != 0 {
                    actor.contact.landing.entry.velocity_y =
                        initial_velocity.y.wrapping_add(vertical);
                }
                force_queries += 1;
                services
                    .query_contact(actor, GroundPosition { x, y })
                    .map(|contact| contact.is_some())
            },
        )?;
        set_velocity(actor, forced.velocity);
        actor.word_100 = forced.active_word;
    }
    if let Some(route) = &water
        && previous_wet != actor.word_f8
    {
        (route.notify)(WaterMotionEvent::Changed, actor, services)?;
    }

    let mut progress = DryMotionProgress {
        sweeps: 0,
        responses: 0,
        remaining: ONE,
    };
    if actor.contact.landing.entry.word_104 != 0
        && let Some(route) = &attached
    {
        let scale = (route.coefficient_c0)(services)?;
        actor.contact.landing.velocity_x = fixed_mul(actor.contact.landing.velocity_x, scale);
        actor.contact.landing.entry.velocity_y =
            fixed_mul(actor.contact.landing.entry.velocity_y, scale);
        while progress.sweeps < 2 && progress.remaining != 0 {
            let hit = (route.sweep)(actor, &mut progress.remaining, services)?;
            progress.sweeps += 1;
            if let Some(hit) = hit {
                (route.contact)(actor, hit, services)?;
                progress.responses += 1;
            }
        }
        (route.finish)(actor, services)?;
        actor.contact.landing.angular_velocity_e0 = 0;
    } else {
        while progress.sweeps < 2 && progress.remaining != 0 {
            let position = actor.contact.landing.position;
            let current_velocity = velocity(actor);
            let step =
                ballistic_motion_step(position, current_velocity, progress.remaining, |x, y| {
                    services.query_contact(actor, GroundPosition { x, y })
                })
                .map_err(DryMotionError::Sweep)?;
            actor.contact.landing.position = step.position;
            progress.remaining = step.remaining;
            progress.sweeps += 1;
            if let Some(contact) = step.contact {
                // A returned contact always carries an edge in the checked leaf.
                let raw_edge = step.edge_word.ok_or(DryMotionError::MissingContactEdge)?;
                if !routed && (raw_edge != 3 || actor.contact.landing.entry.word_8c != 0x7b) {
                    return Ok(DryMotionOutcome::UnsupportedContact {
                        contact,
                        raw_edge,
                        progress,
                    });
                }
                services.select_contact(contact);
                actor.contact.contact_velocity = services.contact_velocity(contact);
                if response(actor, raw_edge, &registry, services)? {
                    services.set_contact_velocity(contact, actor.contact.contact_velocity);
                }
                progress.responses += 1;
            }
        }

        let angular = angular_motion_words(AngularMotionInput {
            velocity: velocity(actor),
            coefficient_98: actor.word_98,
            previous_e0: actor.contact.landing.angular_velocity_e0,
            previous_d4: actor.contact.landing.angle_d4 as i32,
        })
        .map_err(DryMotionError::Angular)?;
        actor.contact.landing.angular_velocity_e0 = angular.word_e0;
        actor.contact.landing.angle_d4 = angular.word_d4 as u32;
    }
    actor.contact.landing.velocity_x = actor
        .contact
        .landing
        .velocity_x
        .clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT);
    actor.contact.landing.entry.velocity_y = actor
        .contact
        .landing
        .entry
        .velocity_y
        .clamp(-VELOCITY_LIMIT, VELOCITY_LIMIT);
    let tail = motion_tail(
        MotionTailStep {
            position: actor.contact.landing.position,
            velocity: velocity(actor),
            delta_f8: actor.word_f8,
            delta_fc: actor.word_fc,
            active_word: actor.word_100,
            sleep_word: actor.contact.landing.wake_f4,
            query_word_128: actor.word_128,
            mask_word_7c: actor.word_7c,
        },
        |position, _, _| {
            services
                .query_contact(actor, position)
                .map(|contact| contact.is_some())
        },
    )?;
    set_velocity(actor, tail.velocity);
    actor.word_100 = tail.active_word;
    actor.contact.landing.wake_f4 = tail.sleep_word;
    Ok(DryMotionOutcome::Updated(progress))
}

fn velocity(actor: &DryMotionWords) -> MotionVelocity {
    actor.contact.landing.velocity()
}

fn set_velocity(actor: &mut DryMotionWords, velocity: MotionVelocity) {
    actor.contact.landing.set_velocity(velocity);
}

fn active_predicate(actor: &DryMotionWords) -> bool {
    let velocity = velocity(actor);
    velocity.x != 0
        || velocity.y != 0
        || actor.word_f8 != 0
        || actor.word_fc != 0
        || actor.word_100 != 0
}

#[cfg(test)]
mod tests;
