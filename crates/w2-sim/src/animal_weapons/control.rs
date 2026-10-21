//! Cached437cc0/40b..40d and4379c0 control chronology.

use crate::cluster_weapons::{RemoteEffect, RemoteSelector, accept_remote_event};
use crate::motion_step::MotionVelocity;
use crate::random::GameRandomStreams;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimalPhase {
    Ground,
    Flight,
    RetiredFlight,
}

impl AnimalPhase {
    pub const fn word(self) -> u32 {
        match self {
            Self::Ground => 0,
            Self::Flight => 1,
            Self::RetiredFlight => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steering {
    Subtract,
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimalRemoteIntent {
    Ignored,
    BeginFlight,
    RetireFlight,
    Detonate,
    ReplaceFuse { milliseconds: i32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightRetirement {
    pub velocity: MotionVelocity,
    /// Virtual6c is40a6a0: it writes body90 (the physical held flag), not an
    /// angular field. Phase1 skips the common physics visit until this clears.
    pub hold_word: u32,
    pub restore_owner_input: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimalState {
    pub phase: AnimalPhase,
    pub steering_word: i32,
    pub facing: i32,
    pub secondary_cue_started: bool,
    /// Descriptorbc copied to body32c. The walking adapter owns its later use.
    pub control_word_bc: i32,
    /// Original394, shared268 visit tick of the last walking cue.
    pub last_sound_tick: u32,
    /// Original15c, accumulated by4363a0 before contact guards.
    pub contact_motion_rate: i32,
    /// Original3b8 and160: deterministic sprite animation, independent of RNG.
    pub animation_phase: i32,
    pub animation_rate: i32,
}

impl AnimalState {
    pub const fn new(velocity: MotionVelocity, control_word_bc: i32) -> Self {
        Self::at(
            crate::ground_step::GroundPosition { x: 0, y: 0 },
            velocity,
            control_word_bc,
        )
    }

    ///435b40/436210 constructor words. Both position additions wrap before
    ///signed division. The rate masks the quotient, not the original sum.
    pub const fn at(
        position: crate::ground_step::GroundPosition,
        velocity: MotionVelocity,
        control_word_bc: i32,
    ) -> Self {
        let sum = position.x.wrapping_add(position.y);
        Self {
            phase: AnimalPhase::Ground,
            steering_word: 0,
            facing: if velocity.x < 0 { -1 } else { 1 },
            secondary_cue_started: false,
            control_word_bc,
            last_sound_tick: 0,
            contact_motion_rate: 0,
            animation_phase: velocity.y.wrapping_add(sum / 25).wrapping_add(velocity.x) & 0xffff,
            animation_rate: (((sum / 256) as u32 & 0xffff) / 20 + 0x10000) as i32,
        }
    }

    /// Stable named words for the normal owner's versioned replay projection.
    /// Packet ownership, remote selector and fuse counters remain in their
    /// existing authoritative records and must not be duplicated here.
    pub const fn canonical_words(self) -> [(&'static str, u32); 9] {
        let Self {
            phase,
            steering_word,
            facing,
            secondary_cue_started,
            control_word_bc,
            last_sound_tick,
            contact_motion_rate,
            animation_phase,
            animation_rate,
        } = self;
        [
            ("phase", phase.word()),
            ("steering", steering_word as u32),
            ("facing", facing as u32),
            ("secondary_cue_started", secondary_cue_started as u32),
            ("control_word_bc", control_word_bc as u32),
            ("last_sound_tick", last_sound_tick),
            ("contact_motion_rate", contact_motion_rate as u32),
            ("animation_phase", animation_phase as u32),
            ("animation_rate", animation_rate as u32),
        ]
    }

    /// The caller has already checked the accepted human tick/turn context.
    /// Flight admission uses the retained nonzero374 descriptor field; it does
    /// not depend on a display label or on the ordinary remote selector.
    pub fn remote_intent(
        &mut self,
        remote: &mut RemoteSelector,
        packet_owner: u32,
        event_owner: u32,
        wet: bool,
        flight_available: bool,
        random: &mut GameRandomStreams,
    ) -> AnimalRemoteIntent {
        if packet_owner != event_owner || wet {
            return AnimalRemoteIntent::Ignored;
        }
        if flight_available {
            match self.phase {
                AnimalPhase::Ground => return AnimalRemoteIntent::BeginFlight,
                AnimalPhase::Flight => return AnimalRemoteIntent::RetireFlight,
                AnimalPhase::RetiredFlight => {}
            }
        }
        if *remote == RemoteSelector::RandomFuse {
            self.control_word_bc = 0;
        }
        match accept_remote_event(remote, packet_owner, event_owner, wet, random) {
            RemoteEffect::Ignored => AnimalRemoteIntent::Ignored,
            RemoteEffect::RequestDetonation => AnimalRemoteIntent::Detonate,
            RemoteEffect::ReplaceFuse { milliseconds } => {
                AnimalRemoteIntent::ReplaceFuse { milliseconds }
            }
        }
    }

    ///40c/40d have an owner+flight guard but no independent wet guard.
    pub fn steer(&mut self, packet_owner: u32, event_owner: u32, steering: Steering) -> bool {
        if packet_owner != event_owner || self.phase != AnimalPhase::Flight {
            return false;
        }
        self.steering_word = match steering {
            Steering::Subtract => self.steering_word.wrapping_sub(0x5b0),
            Steering::Add => self.steering_word.wrapping_add(0x5b0),
        };
        true
    }

    ///4379c0 uses signed division toward zero, then selects facing from the
    /// low16 bits. This transition consumes no RNG and does not itself blast.
    pub fn retire_flight(
        &mut self,
        packet_owner: u32,
        velocity: MotionVelocity,
    ) -> FlightRetirement {
        self.phase = AnimalPhase::RetiredFlight;
        self.facing = if (self.steering_word as u32 & 0xffff) < 0x8000 {
            1
        } else {
            -1
        };
        FlightRetirement {
            velocity: MotionVelocity::new(velocity.x / 3, velocity.y / 3),
            hold_word: 0,
            restore_owner_input: packet_owner != 0,
        }
    }
}

///45cc70 first clears shared3130, then initializes its point rectangle.
///The old extent is discarded on EVERY invocation; the later accumulation
///branch is unreachable in this single-threaded call after that clear.
///These are raw signed16.16 position bits, without scaling or RNG draws.
pub const fn animal_phase_marker(position: crate::ground_step::GroundPosition) -> [u32; 5] {
    [
        1,
        position.x as u32,
        position.y as u32,
        position.x as u32,
        position.y as u32,
    ]
}
