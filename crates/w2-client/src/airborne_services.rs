//! Borrowed, single-terrain services for the manual airborne preview.
//!
//! Geometry uses the existing holder and ordered registry kernels. Sprite pairs
//! and category-nine notifications are explicit preview models, not recovered
//! provider/registry internals. No actor initialization or host work occurs.

use std::fmt;

use w2_sim::contact_registry::{
    ContactRegistryError, PreparedContacts, RegistryActor, RegistryBody,
};
use w2_sim::dry_motion_update::{DryMotionServices, DryMotionWords};
use w2_sim::ground_step::GroundPosition;
use w2_sim::holder_overlap::WordOverlapError;
use w2_sim::motion_step::MotionVelocity;
use w2_sim::terrain::MonoMask;
use w2_sim::worm_landing::{WormLandingServices, WormLandingWords};
use w2_sim::worm_state_entry::{WormStateEntryServices, WormStateEntryWords};

use crate::walk_preview::WalkPreview;

const MASK: u32 = 0xe4_6200;
const FOOTPRINT: u32 = 1;
const TERRAIN: [RegistryBody; 1] = [RegistryBody {
    id: 1,
    position: GroundPosition { x: 0, y: 0 },
    enabled: true,
}];
const TERRAIN_SLOT: [Option<usize>; 1] = [Some(0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewQueryKey {
    pub position: GroundPosition,
    pub mask: u32,
    pub footprint: u32,
}

/// Retained owned preview state; no actor/force defaults are implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewServiceState {
    pub sprite_pair: [u32; 2],
    pub target_velocity: MotionVelocity,
    pub excluded: bool,
    pub query_key: Option<PreviewQueryKey>,
}

impl Default for PreviewServiceState {
    fn default() -> Self {
        Self {
            sprite_pair: [0; 2],
            target_velocity: MotionVelocity { x: 0, y: 0 },
            excluded: false,
            query_key: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewServiceError {
    Registry(ContactRegistryError<WordOverlapError>),
    UnsupportedMask(u32),
    UnsupportedFootprint(u32),
    UnsupportedCategory(u32),
    UnsupportedFreeWord(u32),
}

impl fmt::Display for PreviewServiceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registry(error) => write!(formatter, "Preview terrain contact failed: {error}"),
            Self::UnsupportedMask(word) => {
                write!(formatter, "Unsupported preview contact mask {word:#x}.")
            }
            Self::UnsupportedFootprint(word) => write!(
                formatter,
                "Unsupported preview footprint identity {word:#x}."
            ),
            Self::UnsupportedCategory(word) => {
                write!(formatter, "Unsupported preview actor category {word:#x}.")
            }
            Self::UnsupportedFreeWord(word) => {
                write!(formatter, "Unsupported preview free request {word:#x}.")
            }
        }
    }
}

impl std::error::Error for PreviewServiceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Registry(error) => Some(error),
            _ => None,
        }
    }
}

/// The one distinct enabled category-18 body at origin zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TerrainContact;

pub(crate) struct AirborneServices<'a> {
    walk: &'a WalkPreview,
    terrain: MonoMask<'a>,
    state: &'a mut PreviewServiceState,
}

impl<'a> AirborneServices<'a> {
    pub fn new(
        walk: &'a WalkPreview,
        terrain: MonoMask<'a>,
        state: &'a mut PreviewServiceState,
    ) -> Self {
        Self {
            walk,
            terrain,
            state,
        }
    }

    fn validate(mask: u32, footprint: u32) -> Result<(), PreviewServiceError> {
        if mask != 0 && mask != MASK {
            return Err(PreviewServiceError::UnsupportedMask(mask));
        }
        if mask != 0 && footprint != FOOTPRINT {
            return Err(PreviewServiceError::UnsupportedFootprint(footprint));
        }
        Ok(())
    }

    fn query(
        &mut self,
        current: GroundPosition,
        mask: u32,
        footprint: u32,
        requested: GroundPosition,
    ) -> Result<Option<TerrainContact>, PreviewServiceError> {
        // Original zero queries neither inspect source identity nor change the
        // key/exclusion state. The constant selected query kind is implicit.
        if mask == 0 {
            return Ok(None);
        }
        Self::validate(mask, footprint)?;
        let key = PreviewQueryKey {
            position: current,
            mask,
            footprint,
        };
        let refresh = self.state.query_key != Some(key);
        let mut buckets: [&[Option<usize>]; 32] = [&[]; 32];
        buckets[18] = &TERRAIN_SLOT;
        let walk = self.walk;
        let terrain = self.terrain;
        let prepared = PreparedContacts::prepare(
            RegistryActor {
                id: 0,
                current_position: current,
                categories: if refresh { mask } else { 0 },
            },
            &TERRAIN,
            &buckets,
            &[self.state.excluded],
            |_, dx, dy| walk.overlap_relative(terrain, dx, dy),
        )
        .map_err(PreviewServiceError::Registry)?;
        if refresh {
            self.state.excluded = prepared.exclusion_flags()[0];
            self.state.query_key = Some(key);
        }
        prepared
            .first_contact(requested, mask, |_, dx, dy| {
                walk.overlap_relative(terrain, dx, dy)
            })
            .map(|contact| contact.map(|_| TerrainContact))
            .map_err(PreviewServiceError::Registry)
    }

    fn category(actor: &WormStateEntryWords) -> Result<(), PreviewServiceError> {
        if actor.word_78 == 9 {
            Ok(())
        } else {
            Err(PreviewServiceError::UnsupportedCategory(actor.word_78))
        }
    }
}

impl WormStateEntryServices for AirborneServices<'_> {
    type Error = PreviewServiceError;
    fn get_sprite_pair(&mut self, actor: &WormStateEntryWords) -> Result<[u32; 2], Self::Error> {
        Self::category(actor)?;
        Ok(self.state.sprite_pair)
    }
    fn clear_sprite(&mut self, _: &WormStateEntryWords) -> Result<(), Self::Error> {
        self.state.sprite_pair = [0; 2];
        Ok(())
    }
    fn push_sprite(&mut self, _: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        // Phase zero is this preview's provider policy, not animation recovery.
        self.state.sprite_pair = [word, 0];
        Ok(())
    }
    fn remove_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        Self::category(actor)
    }
    fn insert_registry(&mut self, actor: &WormStateEntryWords) -> Result<(), Self::Error> {
        Self::category(actor)
    }
    fn free_word(&mut self, _: &WormStateEntryWords, word: u32) -> Result<(), Self::Error> {
        if word == 0 {
            Ok(())
        } else {
            Err(PreviewServiceError::UnsupportedFreeWord(word))
        }
    }
    fn register_state(
        &mut self,
        actor: &WormStateEntryWords,
        _: [u32; 2],
        _: u32,
    ) -> Result<(), Self::Error> {
        // No original registry mutation is claimed by this single-holder model.
        Self::category(actor)
    }
    fn state_flag(
        &mut self,
        actor: &WormStateEntryWords,
        _: [u32; 2],
        _: u32,
    ) -> Result<u32, Self::Error> {
        Self::category(actor)?;
        Ok(0) // Opaque preview-model result, not an original return-value claim.
    }
}

impl WormLandingServices for AirborneServices<'_> {
    fn accept_position(
        &mut self,
        actor: &WormLandingWords,
        requested: GroundPosition,
    ) -> Result<u32, Self::Error> {
        self.query(actor.position, MASK, FOOTPRINT, requested)
            .map(|hit| u32::from(hit.is_none()))
    }
}

impl DryMotionServices for AirborneServices<'_> {
    type Contact = TerrainContact;
    fn prepare_contacts(&mut self, actor: &DryMotionWords) -> Result<(), Self::Error> {
        Self::validate(actor.word_7c, actor.word_128)?;
        let mut buckets: [&[Option<usize>]; 32] = [&[]; 32];
        buckets[18] = &TERRAIN_SLOT;
        let walk = self.walk;
        let terrain = self.terrain;
        let prepared = PreparedContacts::prepare(
            RegistryActor {
                id: 0,
                current_position: actor.contact.landing.position,
                categories: actor.word_7c,
            },
            &TERRAIN,
            &buckets,
            &[self.state.excluded],
            |_, dx, dy| walk.overlap_relative(terrain, dx, dy),
        )
        .map_err(PreviewServiceError::Registry)?;
        self.state.excluded = prepared.exclusion_flags()[0];
        // Direct 450140 preparation does not populate/invalidate query keys.
        Ok(())
    }
    fn query_contact(
        &mut self,
        actor: &DryMotionWords,
        requested: GroundPosition,
    ) -> Result<Option<Self::Contact>, Self::Error> {
        self.query(
            actor.contact.landing.position,
            actor.word_7c,
            actor.word_128,
            requested,
        )
    }
    fn contact_velocity(&self, _: TerrainContact) -> MotionVelocity {
        self.state.target_velocity
    }
    fn set_contact_velocity(&mut self, _: TerrainContact, velocity: MotionVelocity) {
        self.state.target_velocity = velocity;
    }
}
