//! Authoritative components for the supported ordinary offline match.
//!
//! The desktop owner supplies checked resources and explicit original rule
//! inputs. Numeric work is independent of graphics, devices and host clocks.

mod blast;
mod contacts;
mod crater;
mod grave;
mod projectile;
mod roster;
mod shooting;
mod spawn;
mod turn;
mod vector;

pub use blast::{BlastHit, BlastHitError, blast_hit, consume_blast_effect_random};
pub use contacts::{CollisionActor, MatchContacts};
pub use crater::{CraterError, CraterShape, clear_ordinary_crater, crater_shape};
pub use grave::{Grave, GraveEvent};
pub use projectile::{
    BallisticBody, BallisticError, BallisticProfile, BallisticReport, ContactBody,
    ProjectileContactEffect, ProjectileContactState, ProjectileContacts, ProjectileForces,
};
pub use roster::{
    MATCH_WORMS, MAX_ACTIVE_WORMS, MAX_TEAMS, MatchWorm, PlacementError, PlacementPool, Roster,
    RosterError, RosterInput, WORMS_PER_TEAM,
};
pub use shooting::{ShootingState, ShotEffect, ShotPhase};
pub use spawn::{SpawnError, SpawnProfile, initialize_movement};
pub use turn::{
    TurnConfig, TurnEffect, TurnOutcome, TurnPhase, TurnState, owner_mode_ends_control,
};
pub use vector::{NormalizedVector, normalize_vector, phase_vector, vector_phase};
