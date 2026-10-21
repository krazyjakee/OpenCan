use super::FirearmId;

/// Original descriptor fields. Current GAME/WEP overrides must replace the
/// corresponding initialized values before the normal host admits this profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FirearmProfile {
    pub id: FirearmId,
    /// Descriptor50, copied by422bd4 to actor25c; separate from burst count70.
    pub actions: i32,
    /// Signed per-weapon retirement override58; the common turn owner combines
    /// it with the actual accepted OPT retirement policy.
    pub retreat_ms: i32,
    pub shots: i32,
    pub repeat_delay_ms: i32,
    pub trigger_spread_degrees: i32,
    pub rays: i32,
    pub ray_spread_degrees: i32,
    pub collision_mask: u32,
    pub impulse_percent: i32,
    pub damage: i32,
    pub damage_variation_percent: i32,
    pub effect_word: u32,
    pub range_pixels: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirearmProfileError {
    Discriminators,
    ActionCount,
    ShotCount,
    RayCount,
    RepeatDelay,
    Retreat,
    Spread,
    Damage,
    Impulse,
    TerrainComposition,
    Range,
    Effect,
}

impl FirearmProfile {
    /// Symbolic constants recovered from42cde0, not a copied descriptor table.
    pub const fn initialized(id: FirearmId) -> Self {
        Self {
            id,
            actions: if matches!(id, FirearmId::Shotgun) {
                2
            } else {
                1
            },
            retreat_ms: 0,
            shots: match id {
                FirearmId::Shotgun => 1,
                FirearmId::Handgun => 3,
                FirearmId::Uzi => 10,
                FirearmId::Minigun => 20,
            },
            repeat_delay_ms: if matches!(id, FirearmId::Shotgun | FirearmId::Handgun) {
                500
            } else {
                0
            },
            trigger_spread_degrees: match id {
                FirearmId::Shotgun => 0,
                FirearmId::Handgun | FirearmId::Uzi => 5,
                FirearmId::Minigun => 20,
            },
            rays: 1,
            ray_spread_degrees: 0,
            collision_mask: 0xe47e00,
            impulse_percent: if matches!(id, FirearmId::Shotgun | FirearmId::Handgun) {
                100
            } else {
                200
            },
            damage: if matches!(id, FirearmId::Shotgun) {
                25
            } else {
                5
            },
            damage_variation_percent: 0,
            effect_word: match id {
                FirearmId::Shotgun => 2,
                FirearmId::Handgun => 4,
                FirearmId::Uzi => 5,
                FirearmId::Minigun => 3,
            },
            range_pixels: 1920,
        }
    }

    /// Explicit admitted domains keep unsupported settings diagnostic before
    /// any actor/RNG/inventory mutation. Counts/spread/damage/impulse use the
    /// recovered unsigned-byte setting domain; the normal host supplies its
    /// complete indexed/material terrain composer, including the >=75 branch. Zero shots is diagnosed: the original still
    /// enters its first-shot path and can then divide by that zero on a hit.
    pub fn checked(self, discriminators: [u32; 3]) -> Result<Self, FirearmProfileError> {
        let fail = if discriminators != self.id.discriminators() {
            Some(FirearmProfileError::Discriminators)
        } else if !(1..=255).contains(&self.actions) {
            Some(FirearmProfileError::ActionCount)
        } else if !(1..=255).contains(&self.shots) {
            Some(FirearmProfileError::ShotCount)
        } else if !(0..=255).contains(&self.rays) {
            Some(FirearmProfileError::RayCount)
        } else if !(0..=255000).contains(&self.repeat_delay_ms) {
            Some(FirearmProfileError::RepeatDelay)
        } else if !(-128000..=127000).contains(&self.retreat_ms) || self.retreat_ms % 1000 != 0 {
            Some(FirearmProfileError::Retreat)
        } else if !(0..=255).contains(&self.trigger_spread_degrees)
            || !(0..=255).contains(&self.ray_spread_degrees)
        {
            Some(FirearmProfileError::Spread)
        } else if !(0..=200).contains(&self.damage)
            || !(0..=100).contains(&self.damage_variation_percent)
        {
            Some(FirearmProfileError::Damage)
        } else if !(0..=255).contains(&self.impulse_percent) {
            Some(FirearmProfileError::Impulse)
        } else if !(0..=1920).contains(&self.range_pixels) {
            Some(FirearmProfileError::Range)
        } else if self.effect_word > 5 {
            Some(FirearmProfileError::Effect)
        } else {
            None
        };
        fail.map_or(Ok(self), Err)
    }

    pub const fn aim_resource(self) -> u32 {
        match self.id {
            FirearmId::Shotgun => 0x189,
            FirearmId::Handgun => 0x198,
            FirearmId::Uzi => 0x17d,
            FirearmId::Minigun => 0x1a4,
        }
    }

    pub const fn draw_resource(self) -> u32 {
        self.aim_resource() - 3
    }

    pub const fn after_resource(self) -> u32 {
        if matches!(self.id, FirearmId::Shotgun) {
            0x18f
        } else {
            self.aim_resource() + 3
        }
    }

    pub const fn after_visits(self) -> i32 {
        match self.id {
            FirearmId::Shotgun => 10,
            FirearmId::Handgun | FirearmId::Uzi => 2,
            FirearmId::Minigun => 0,
        }
    }
}
