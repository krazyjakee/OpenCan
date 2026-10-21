/// One freshly read candidate from the authoritative collision registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactCandidate {
    pub entity: u32,
    /// Original virtual50 result. This is not a task class or weapon ID.
    pub category: u8,
    /// Original virtual5c position, in signed 16.16 coordinates.
    pub position: [i32; 2],
    /// Original virtualf0 result, consulted only by direct attacks.
    pub filtered: bool,
}

/// The twelve arguments to the shared4218c0 contact routine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactSpec {
    pub center: [i32; 2],
    pub half_extent: [i32; 2],
    pub damage: i32,
    pub impulse: [i32; 2],
    pub kind: u32,
    pub sound: u32,
    pub effect: u32,
    pub category_mask: u32,
    /// Nonzero final argument: flat damage, source exclusion and virtualf0 gate.
    pub direct: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactError {
    Extent,
    FalloffDenominator,
    Facing,
    Aim,
}

/// Copied426 payload, delivered synchronously to the existing entity receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ContactHit {
    pub kind: u32,
    pub origin: [i32; 2],
    pub impulse: [i32; 2],
    pub damage: i32,
}

impl ContactHit {
    pub const fn words(self) -> [i32; 6] {
        [
            self.kind as i32,
            self.origin[0],
            self.origin[1],
            self.impulse[0],
            self.impulse[1],
            self.damage,
        ]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ContactReceipt {
    /// Deliveries, including a receiver which suppresses a repeated hit.
    pub deliveries: u32,
}

/// Adapter to the existing registry and actor/body event receivers.
///
/// `next` must read the live candidate after the previous delivery and effects.
/// `hit` must apply426 immediately, including its per-prefix guard, raw gates,
/// impulse, health, voice and recovery work. A queued list of later hits does
/// not implement this contract. The containing match transaction owns rollback.
pub trait MeleeContacts {
    type Cursor;
    type Error;

    fn begin(&mut self) -> Result<Self::Cursor, Self::Error>;
    fn next(&mut self, cursor: &mut Self::Cursor) -> Result<Option<ContactCandidate>, Self::Error>;
    fn hit(&mut self, source: u32, target: u32, hit: ContactHit) -> Result<(), Self::Error>;
    ///45c000 cue/kind, with unit volume/pitch and final word0.
    fn sound(&mut self, source: u32, sound: u32, kind: u32) -> Result<(), Self::Error>;
    fn effect(&mut self, source: u32, center: [i32; 2], resource: u32) -> Result<(), Self::Error>;
}

impl ContactSpec {
    /// Diagnose invalid geometry before obtaining a registry cursor.
    pub fn checked(self) -> Result<Self, ContactError> {
        if self.half_extent.iter().any(|&extent| extent <= 0) {
            return Err(ContactError::Extent);
        }
        if !self.direct && self.falloff_denominator() == 0 {
            return Err(ContactError::FalloffDenominator);
        }
        Ok(self)
    }

    fn falloff_denominator(self) -> i32 {
        self.half_extent[0].wrapping_add(self.half_extent[1]) >> 16
    }

    /// Exact strict rectangle and integer falloff of421968..421a0b.
    /// Callers admit checked geometry before beginning a transaction.
    pub fn hit_for(self, source: u32, candidate: ContactCandidate) -> Option<ContactHit> {
        let mask = self.category_mask & !0x40000;
        if mask & (1u32 << (candidate.category & 31)) == 0
            || (self.direct && (candidate.entity == source || candidate.filtered))
        {
            return None;
        }
        let dx = self.center[0]
            .wrapping_sub(candidate.position[0])
            .wrapping_abs();
        let dy = self.center[1]
            .wrapping_sub(candidate.position[1])
            .wrapping_abs();
        if dx >= self.half_extent[0] || dy >= self.half_extent[1] {
            return None;
        }
        let damage = if self.direct {
            self.damage
        } else {
            let denominator = self.falloff_denominator();
            // Invalid input remains diagnostic; never turn a divide fault into a hit.
            if denominator == 0 {
                return None;
            }
            let mut distance = (dx.wrapping_add(dy) >> 16).wrapping_sub(4);
            if distance < 4 {
                distance = 0;
            }
            denominator
                .wrapping_sub(distance)
                .wrapping_mul(self.damage)
                .checked_div(denominator)?
        };
        Some(ContactHit {
            kind: self.kind,
            origin: self.center,
            impulse: self.impulse,
            damage,
        })
    }
}

/// Visit every eligible contact in the caller's original registry order.
/// Sound and effect are emitted per delivery, after its synchronous receiver.
pub fn visit_contacts<W: MeleeContacts>(
    world: &mut W,
    source: u32,
    spec: ContactSpec,
) -> Result<ContactReceipt, W::Error> {
    let mut cursor = world.begin()?;
    let mut receipt = ContactReceipt::default();
    while let Some(candidate) = world.next(&mut cursor)? {
        if let Some(hit) = spec.hit_for(source, candidate) {
            world.hit(source, candidate.entity, hit)?;
            receipt.deliveries = receipt.deliveries.wrapping_add(1);
            if spec.sound != 0 {
                world.sound(source, spec.sound, 3)?;
            }
            if spec.effect != 0 {
                world.effect(source, spec.center, spec.effect)?;
            }
        }
    }
    Ok(receipt)
}
