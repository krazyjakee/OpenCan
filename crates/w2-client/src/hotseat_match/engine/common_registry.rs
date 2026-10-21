//! Shared physical registry metadata recovered from4403e0,40a3c0,417ea0,
//! 40aa38/418698 and41a740. Physical traversal and mutable drawing rank are
//! separate. No simulation body, task updater, animation clock or RNG lives
//! here; the normal owners register their actual construction/destruction.

use std::collections::HashMap;

const NATIVE_CAPACITY: usize = 256;
//All existing normal identities can coexist without borrowing an actor/grave
//slot for effects. The original256-ID allocator remains the initial prefix.
const CAPACITY: usize = super::MAX_MATCH_PROJECTILES + 2 * w2_sim::hotseat_match::MATCH_WORMS;
//An extended task pool mints further IDs only after the retained prefix is
//exhausted; the original allocator never refuses a task constructor.
const MAX_CAPACITY: usize = super::MAX_PROJECTILE_POOL + 2 * w2_sim::hotseat_match::MATCH_WORMS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::hotseat_match) enum RegistryEntity {
    Actor { slot: u8 },
    Projectile { slot: u16, order: u64 },
    Grave { slot: u16, order: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum RegistrationKind {
    PhysicalAppend,
    PhysicalFront,
    NonPhysical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum RegistryEvent {
    Insert {
        entity: RegistryEntity,
        kind: RegistrationKind,
        source_actor: Option<usize>,
        parent_address: Option<[u32; 2]>,
    },
    Remove {
        entity: RegistryEntity,
    },
    Promote {
        entity: RegistryEntity,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct RegistryEntry {
    pub id: u16,
    pub entity: RegistryEntity,
    pub rank: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct CommonRegistry {
    entries: Vec<Option<RegistryEntry>>,
    ///Live entity -> ID; the same mapping `entries` holds, for O(1) lookups.
    ids: HashMap<RegistryEntity, u16>,
    physical: Vec<u16>,
    active_count: usize,
    free: Vec<u16>,
    free_count: usize,
}

impl Default for CommonRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl CommonRegistry {
    pub fn new() -> Self {
        //44045d..440493 constructs256 IDs, popped255..0. Preserve that
        //prefix exactly; only after exhaustion use this port's bounded extra
        //IDs. IDs do not affect ranks, traversal, constructor order or physics.
        Self {
            entries: vec![None; CAPACITY],
            ids: HashMap::with_capacity(CAPACITY),
            physical: vec![0; CAPACITY],
            active_count: 0,
            free: (0..CAPACITY)
                .map(|index| {
                    let extension = CAPACITY - NATIVE_CAPACITY;
                    if index < extension {
                        (NATIVE_CAPACITY + index) as u16
                    } else {
                        (index - extension) as u16
                    }
                })
                .collect(),
            free_count: CAPACITY,
        }
    }

    ///Replay fingerprints retain live traversal and the exact next free ID;
    ///unused backing cells have no canonical meaning. Type tags distinguish
    ///principal, projectile and grave slots even when their numbers coincide.
    pub fn canonical_words(&self) -> Vec<u32> {
        let mut words = Vec::with_capacity(2 + self.active_count * 6 + self.free_count);
        words.extend([self.active_count as u32, self.free_count as u32]);
        for entry in self.physical_entries() {
            let (kind, slot, order) = match entry.entity {
                RegistryEntity::Actor { slot } => (0, u32::from(slot), 0),
                RegistryEntity::Projectile { slot, order } => (1, u32::from(slot), order),
                RegistryEntity::Grave { slot, order } => (2, u32::from(slot), order),
            };
            words.extend([
                u32::from(entry.id),
                kind,
                slot,
                order as u32,
                (order >> 32) as u32,
                entry.rank,
            ]);
        }
        words.extend(self.free[..self.free_count].iter().map(|&id| u32::from(id)));
        words
    }

    pub fn id(&self, entity: RegistryEntity) -> Option<u16> {
        self.ids.get(&entity).copied()
    }

    pub fn rank(&self, entity: RegistryEntity) -> Option<u32> {
        let id = self.id(entity)?;
        self.entries[usize::from(id)].map(|entry| entry.rank)
    }

    pub fn physical_entries(&self) -> impl ExactSizeIterator<Item = RegistryEntry> + '_ {
        self.physical[..self.active_count].iter().map(|&id| {
            self.entries[usize::from(id)].expect("live physical ID has its retained entry")
        })
    }

    ///Append a live physical ID, assign the old active count, then execute
    ///the constructor's exact move-to-front rank operation. All preflight
    ///failures retain both arrays, free stack and every existing rank.
    pub fn insert(&mut self, entity: RegistryEntity) -> Result<u16, &'static str> {
        let id = self.append(entity)?;
        self.promote_id(id);
        Ok(id)
    }

    ///435b40 performs allocation and append without the separate rank-front
    ///suffix used by40a3c0/417ea0/451cb0/4580f0. The family owner chooses
    ///its actual constructor path; a generic projectile is not promoted.
    pub fn append(&mut self, entity: RegistryEntity) -> Result<u16, &'static str> {
        if self.id(entity).is_some() {
            return Err("The physical identity is already registered.");
        }
        let id = if self.free_count == 0 {
            if self.entries.len() >= MAX_CAPACITY {
                return Err("The bounded normal physical registry is full.");
            }
            self.entries.push(None);
            self.physical.push(0);
            self.free.push(0);
            (self.entries.len() - 1) as u16
        } else {
            self.free_count -= 1;
            self.free[self.free_count]
        };
        self.entries[usize::from(id)] = Some(RegistryEntry {
            id,
            entity,
            rank: self.active_count as u32,
        });
        self.ids.insert(entity, id);
        self.physical[self.active_count] = id;
        self.active_count += 1;
        Ok(id)
    }

    pub fn promote(&mut self, entity: RegistryEntity) -> Result<(), &'static str> {
        let id = self
            .id(entity)
            .ok_or("The physical identity is not registered.")?;
        self.promote_id(id);
        Ok(())
    }

    fn promote_id(&mut self, id: u16) {
        let old = self.entries[usize::from(id)]
            .expect("registered identity")
            .rank;
        if old == 0 {
            return;
        }
        for &live in &self.physical[..self.active_count] {
            let entry = self.entries[usize::from(live)]
                .as_mut()
                .expect("live physical identity");
            if entry.rank < old {
                entry.rank += 1;
            }
        }
        self.entries[usize::from(id)]
            .as_mut()
            .expect("registered identity")
            .rank = 0;
    }

    ///Destruction closes the rank gap, replaces the physical traversal cell
    ///with its last live ID, then pushes the released ID on the free stack.
    pub fn remove(&mut self, entity: RegistryEntity) -> Result<(), &'static str> {
        let id = self
            .id(entity)
            .ok_or("The physical identity is not registered.")?;
        let removed = self.entries[usize::from(id)].expect("registered identity");
        let physical = self.physical[..self.active_count]
            .iter()
            .position(|&live| live == id)
            .expect("registered identity has a physical traversal cell");
        for &live in &self.physical[..self.active_count] {
            let entry = self.entries[usize::from(live)]
                .as_mut()
                .expect("live physical identity");
            if entry.rank > removed.rank {
                entry.rank -= 1;
            }
        }
        self.active_count -= 1;
        self.physical[physical] = self.physical[self.active_count];
        self.entries[usize::from(id)] = None;
        self.ids.remove(&entity);
        self.free[self.free_count] = id;
        self.free_count += 1;
        Ok(())
    }
}
