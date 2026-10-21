use super::{ContactCandidate, ContactHit, DragonBallProfile, MeleeContacts, directed_impulse};

/// One409e80 task in the normal match's existing ordered child registry.
/// Packet/source identities remain supplied by the normal firing factory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragonBallTask {
    pub profile: DragonBallProfile,
    pub packet: [i32; 11],
    pub position: [i32; 2],
    pub phase: i32,
    pub remaining_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragonBallPresentation {
    pub position: [i32; 2],
    pub phase: i32,
    pub resource: u32,
}

impl DragonBallTask {
    ///40a050 stops after the first strict4x20 contact. It applies neither
    /// source exclusion nor the virtualf0 gate of4218c0 direct attacks.
    pub fn hit_for(&self, candidate: ContactCandidate) -> Option<ContactHit> {
        if 0x806600 & (1u32 << (candidate.category & 31)) == 0
            || self.position[0]
                .wrapping_sub(candidate.position[0])
                .wrapping_abs()
                >= 4 << 16
            || self.position[1]
                .wrapping_sub(candidate.position[1])
                .wrapping_abs()
                >= 20 << 16
        {
            return None;
        }
        Some(ContactHit {
            kind: 5,
            origin: self.position,
            impulse: directed_impulse(
                self.profile.angle_degrees,
                self.profile.strength,
                if self.packet[4] < 0 { -1 } else { 1 },
            )
            .ok()?,
            damage: self.profile.damage,
        })
    }

    pub fn visit_contact<W: MeleeContacts>(
        &self,
        world: &mut W,
        source: u32,
    ) -> Result<bool, W::Error> {
        let mut cursor = world.begin()?;
        while let Some(candidate) = world.next(&mut cursor)? {
            if let Some(hit) = self.hit_for(candidate) {
                world.hit(source, candidate.entity, hit)?;
                world.sound(source, self.profile.contact_sound, 5)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub const fn new(profile: DragonBallProfile, packet: [i32; 11]) -> Self {
        Self {
            profile,
            packet,
            position: [packet[2], packet[3]],
            phase: 0,
            remaining_ms: profile.active_ms,
        }
    }

    ///40a1fd..40a24f precedes contact and terrain checks on every3ea visit.
    /// False terminates with effect1f8 without running another contact query.
    pub fn begin_visit(&mut self) -> bool {
        self.phase = self.phase.wrapping_add(0x1999);
        self.position[0] = self.position[0].wrapping_add(self.packet[4].wrapping_mul(6));
        if self.remaining_ms == 0 {
            return false;
        }
        self.remaining_ms = self.remaining_ms.wrapping_sub(20).max(0);
        self.remaining_ms != 0
    }

    /// Existing horizontal fixed-coordinate world limits, expanded32 pixels.
    /// Strict comparisons leave a task exactly on the expanded edge alive.
    pub fn beyond_horizontal_limit(&self, left: i32, right: i32) -> bool {
        left.wrapping_sub(32 << 16) > self.position[0]
            || right.wrapping_add(32 << 16) < self.position[0]
    }

    pub const fn presentation(&self) -> DragonBallPresentation {
        DragonBallPresentation {
            position: self.position,
            phase: self.phase,
            resource: self.profile.resource | if self.packet[4] < 0 { 0x40000 } else { 0 },
        }
    }
}
