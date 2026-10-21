//! Retained child order for the normal task broadcaster. Physical registry
//! removal uses swap-last;412000 visits each parent's actual append order.
//! Address5 owns Spark, debris and45c120 children in one chronology.

use super::common_registry::{RegistryEntity, RegistryEvent};
use w2_sim::hotseat_match::{MATCH_WORMS, MAX_TEAMS};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Task5Child {
    Entity(RegistryEntity),
    Scene { slot: u16, order: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TaskEvent {
    Registry(RegistryEvent),
    SceneInsert { slot: u16, order: u64 },
    SceneRemove { slot: u16, order: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) enum DrawTaskVisit {
    SceneRoot,
    ///407e40 actual3eb arm407f32 calls409330 BEFORE this team's412000.
    ///This visit is not itself an admitted/sorted draw pointer.
    TeamPrefix {
        raw_team: u32,
    },
    ///404930 persistent task7/0, constructed after teams by4269d0.
    CommonSprites,
    Entity(RegistryEntity),
    SceneChild {
        slot: u16,
        order: u64,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct DrawTasks {
    address5: Vec<Task5Child>,
    projectiles: Vec<RegistryEntity>,
    teams: [Vec<RegistryEntity>; MAX_TEAMS],
}

impl DrawTasks {
    fn entity_groups(&self) -> impl Iterator<Item = &Vec<RegistryEntity>> {
        core::iter::once(&self.projectiles).chain(self.teams.iter())
    }

    pub fn insert(&mut self, entity: RegistryEntity, address: [u32; 2]) -> Result<(), String> {
        let in_bounds = match entity {
            RegistryEntity::Actor { slot } => usize::from(slot) < MATCH_WORMS,
            RegistryEntity::Projectile { slot, .. } => {
                usize::from(slot) < super::MAX_PROJECTILE_POOL
            }
            RegistryEntity::Grave { slot, .. } => usize::from(slot) < MATCH_WORMS,
        };
        if !in_bounds {
            return Err("The task identity is outside its normal owner pool.".to_owned());
        }
        if self.address5.contains(&Task5Child::Entity(entity))
            || self.entity_groups().any(|group| group.contains(&entity))
        {
            return Err("The normal task identity is already attached to a parent.".to_owned());
        }
        if address == [5, 0] {
            if self.address5.len()
                == super::MAX_PROJECTILE_POOL + super::environment_rules::SceneTasks::CAPACITY
            {
                return Err("The normal task parent exceeds its live child bound.".to_owned());
            }
            self.address5.push(Task5Child::Entity(entity));
            return Ok(());
        }
        let group = match address {
            [6, 0] => &mut self.projectiles,
            [2, team] if (1..=MAX_TEAMS as u32).contains(&team) => {
                &mut self.teams[(team - 1) as usize]
            }
            _ => {
                return Err(
                    "The constructed task has no supported original parent address.".to_owned(),
                );
            }
        };
        if group.len() == super::MAX_PROJECTILE_POOL + MATCH_WORMS {
            return Err("The normal task parent exceeds its live child bound.".to_owned());
        }
        group.push(entity);
        Ok(())
    }

    fn insert_scene(&mut self, slot: u16, order: u64) -> Result<(), String> {
        if usize::from(slot) >= super::environment_rules::SceneTasks::CAPACITY {
            return Err("The scene task identity is outside its normal owner pool.".to_owned());
        }
        if self
            .address5
            .iter()
            .any(|child| matches!(child, Task5Child::Scene { slot: live, .. } if *live == slot))
        {
            return Err("The scene task slot is already attached to address5.".to_owned());
        }
        if self.address5.len()
            == super::MAX_PROJECTILE_POOL + super::environment_rules::SceneTasks::CAPACITY
        {
            return Err("The normal task parent exceeds its live child bound.".to_owned());
        }
        self.address5.push(Task5Child::Scene { slot, order });
        Ok(())
    }

    ///One actual constructor/removal stream, including nonphysical scene tasks.
    pub fn apply_tasks(&mut self, events: &[TaskEvent]) -> Result<(), String> {
        for event in events {
            match *event {
                TaskEvent::Registry(event) => self.apply(core::slice::from_ref(&event))?,
                TaskEvent::SceneInsert { slot, order } => self.insert_scene(slot, order)?,
                TaskEvent::SceneRemove { slot, order } => {
                    let child = Task5Child::Scene { slot, order };
                    let index = self
                        .address5
                        .iter()
                        .position(|&live| live == child)
                        .ok_or("The removed scene task is absent from address5.")?;
                    self.address5.remove(index);
                }
            }
        }
        Ok(())
    }

    pub fn address5_children(&self) -> impl Iterator<Item = Task5Child> + '_ {
        self.address5.iter().copied()
    }

    ///Initial world construction already supplies the actual registry order.
    pub fn apply(&mut self, events: &[RegistryEvent]) -> Result<(), String> {
        for event in events {
            match *event {
                RegistryEvent::Insert {
                    entity,
                    parent_address,
                    ..
                } => self.insert(
                    entity,
                    parent_address
                        .ok_or("The task constructor has no recovered parent address.")?,
                )?,
                RegistryEvent::Remove { entity } => {
                    if let Some(index) = self
                        .address5
                        .iter()
                        .position(|&child| child == Task5Child::Entity(entity))
                    {
                        self.address5.remove(index);
                        continue;
                    }
                    let mut found = false;
                    for group in
                        core::iter::once(&mut self.projectiles).chain(self.teams.iter_mut())
                    {
                        if let Some(index) = group.iter().position(|&child| child == entity) {
                            group.remove(index);
                            found = true;
                            break;
                        }
                    }
                    if !found {
                        return Err(
                            "The removed task is absent from its retained parent.".to_owned()
                        );
                    }
                }
                RegistryEvent::Promote { .. } => {}
            }
        }
        Ok(())
    }

    pub fn visits_with_team_prefixes(
        &self,
        registered: usize,
    ) -> Result<Vec<DrawTaskVisit>, String> {
        if registered > MAX_TEAMS
            || self.teams[registered..]
                .iter()
                .any(|children| !children.is_empty())
        {
            return Err("Draw tasks contain an unregistered physical team parent.".to_owned());
        }
        Ok(self.visits_inner(Some(registered)))
    }

    fn visits_inner(&self, registered: Option<usize>) -> Vec<DrawTaskVisit> {
        //426430: address5, address6, Scene(address12), Teams1..N, task7.
        //45c120 attaches scene children to address5, never Scene45a700.
        let mut visits = Vec::with_capacity(
            self.address5.len()
                + self.entity_groups().map(Vec::len).sum::<usize>()
                + 2
                + registered.unwrap_or(0),
        );
        visits.extend(self.address5.iter().map(|&child| match child {
            Task5Child::Entity(entity) => DrawTaskVisit::Entity(entity),
            Task5Child::Scene { slot, order } => DrawTaskVisit::SceneChild { slot, order },
        }));
        visits.extend(self.projectiles.iter().copied().map(DrawTaskVisit::Entity));
        visits.push(DrawTaskVisit::SceneRoot);
        for (team, children) in self.teams.iter().enumerate() {
            if registered.is_some_and(|count| team < count) {
                visits.push(DrawTaskVisit::TeamPrefix {
                    raw_team: team as u32 + 1,
                });
            }
            visits.extend(children.iter().copied().map(DrawTaskVisit::Entity));
        }
        visits.push(DrawTaskVisit::CommonSprites);
        visits
    }

    pub fn canonical_words(&self) -> Vec<u32> {
        let mut words = vec![self.address5.len() as u32];
        for child in &self.address5 {
            match *child {
                Task5Child::Entity(entity) => Self::entity_words(&mut words, entity),
                Task5Child::Scene { slot, order } => {
                    words.extend([3, u32::from(slot), order as u32, (order >> 32) as u32])
                }
            }
        }
        for group in self.entity_groups() {
            words.push(group.len() as u32);
            for &entity in group {
                Self::entity_words(&mut words, entity);
            }
        }
        words
    }

    fn entity_words(words: &mut Vec<u32>, entity: RegistryEntity) {
        let (kind, slot, order) = match entity {
            RegistryEntity::Actor { slot } => (0, u32::from(slot), 0),
            RegistryEntity::Projectile { slot, order } => (1, u32::from(slot), order),
            RegistryEntity::Grave { slot, order } => (2, u32::from(slot), order),
        };
        words.extend([kind, slot, order as u32, (order >> 32) as u32]);
    }
}
