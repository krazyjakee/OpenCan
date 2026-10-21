//! Short-lived scalar access to the SAME prepared actor's attachment storage.
//! The sole mobility constraint kernel owns C8/D0/D4 arithmetic and ordering.
use super::{MovementSessionError, match_services::MovementMatchServices};
use crate::ground_step::GroundPosition;
use crate::mobility_tools::constraint::{ConstraintField, ConstraintSegmentField};

impl<const N: usize> MovementMatchServices<'_, N> {
    pub fn constraint_field(
        &self,
        slot: usize,
        field: ConstraintField,
    ) -> Result<u32, MovementSessionError> {
        let actor = self.actor(slot)?;
        let body = actor.words().body.contact.landing;
        let state = actor.constraint();
        Ok(match field {
            ConstraintField::Active104 => body.entry.word_104,
            ConstraintField::AnchorX108 => state.anchor_108.x as u32,
            ConstraintField::AnchorY10c => state.anchor_108.y as u32,
            ConstraintField::Length110 => state.length_110 as u32,
            ConstraintField::Count114 => state.count_114 as u32,
            ConstraintField::VelocityXd8 => body.velocity_x as u32,
            ConstraintField::VelocityYdc => body.entry.velocity_y as u32,
            ConstraintField::AngleD4 => body.angle_d4,
        })
    }

    ///Write exactly one scalar. In particular count257 is a valid retained
    ///partial C8 result; only indexing the bounded buffer checks256.
    pub fn set_constraint_field(
        &mut self,
        slot: usize,
        field: ConstraintField,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        match field {
            ConstraintField::Active104 => {
                actor.movement.words.body.contact.landing.entry.word_104 = value
            }
            ConstraintField::AnchorX108 => actor.constraint.anchor_108.x = value as i32,
            ConstraintField::AnchorY10c => actor.constraint.anchor_108.y = value as i32,
            ConstraintField::Length110 => actor.constraint.length_110 = value as i32,
            ConstraintField::Count114 => actor.constraint.count_114 = value as i32,
            ConstraintField::VelocityXd8 => {
                actor.movement.words.body.contact.landing.velocity_x = value as i32
            }
            ConstraintField::VelocityYdc => {
                actor.movement.words.body.contact.landing.entry.velocity_y = value as i32
            }
            ConstraintField::AngleD4 => actor.movement.words.body.contact.landing.angle_d4 = value,
        }
        Ok(())
    }

    pub fn constraint_segment(
        &self,
        slot: usize,
        index: usize,
        field: ConstraintSegmentField,
    ) -> Result<u32, MovementSessionError> {
        let actor = self.actor(slot)?;
        if actor.words().body.contact.landing.entry.word_130 == 0 {
            return Err(MovementSessionError::Bounds("constraint130 allocation"));
        }
        let segment = actor
            .constraint
            .segments_130
            .get(index)
            .ok_or(MovementSessionError::Bounds("constraint130 segment"))?;
        Ok(match field {
            ConstraintSegmentField::Word0 => segment.word_0,
            ConstraintSegmentField::Angle4 => segment.angle_delta_4 as u32,
        })
    }

    pub fn set_constraint_segment(
        &mut self,
        slot: usize,
        index: usize,
        field: ConstraintSegmentField,
        value: u32,
    ) -> Result<(), MovementSessionError> {
        let actor = self.actor_mut(slot)?;
        if actor.words().body.contact.landing.entry.word_130 == 0 {
            return Err(MovementSessionError::Bounds("constraint130 allocation"));
        }
        let segment = actor
            .constraint
            .segments_130
            .get_mut(index)
            .ok_or(MovementSessionError::Bounds("constraint130 segment"))?;
        match field {
            ConstraintSegmentField::Word0 => segment.word_0 = value,
            ConstraintSegmentField::Angle4 => segment.angle_delta_4 = value as i32,
        }
        Ok(())
    }

    ///130 is the prepared owner's logical allocation-presence word, not an
    ///original native pointer/address. Inline storage is retained on release;
    ///only the kernel chooses which live prefix to clear after allocation.
    pub fn allocate_constraint_segments(
        &mut self,
        slot: usize,
    ) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.entry.word_130 = 1;
        Ok(())
    }
    pub fn release_constraint_segments(&mut self, slot: usize) -> Result<(), MovementSessionError> {
        self.landing_mut(slot)?.entry.word_130 = 0;
        Ok(())
    }

    ///The common FC registry service calls this only after its actual query
    ///accepted the target. No copied actor/state is written back afterwards.
    pub fn commit_registry_position(
        &mut self,
        slot: usize,
        position: GroundPosition,
    ) -> Result<(), MovementSessionError> {
        let body = &mut self.landing_mut(slot)?;
        body.position = position;
        body.wake_f4 = 0;
        Ok(())
    }
}
