//!Address5's fixed3ed broadcaster follows retained constructor order. The
//!snapshot is the SAME staged task tree, advanced only by this journal's exact
//!new registry-event suffix. Physical slot/rank order cannot replace it.

use super::super::{
    common_registry::{RegistryEntity, RegistryEvent},
    draw_tasks::{DrawTasks, Task5Child, TaskEvent},
};
use super::NormalFireContext;

impl NormalFireContext<'_, '_> {
    pub(super) fn advance_children(
        &mut self,
        initial_tasks: &DrawTasks,
        scene: &mut super::super::environment_rules::SceneTasks,
    ) -> Result<(), String> {
        let mut tasks = initial_tasks.clone();
        let initial_children = tasks.address5_children().count();
        //Constructors append and removal preserves order, so the visited
        //children still present always form a prefix; the next visit is the
        //first unvisited child, exactly as a full rescan would find it.
        let mut visited = std::collections::HashSet::with_capacity(initial_children);
        let mut present = 0;
        let mut applied = 0;
        loop {
            let events = self.journal.task_events.len();
            //The journal admits at most its pool-derived lifecycle bound. New
            //children may reuse holes; visits are not capped at256 physical
            //slots, and each new identity requires an admitted insert event.
            if events > super::super::request_journal::MAX_TASK_EVENTS || events < applied {
                return Err(
                    "The common child lifecycle prefix exceeds its journal bound.".to_owned(),
                );
            }
            for event in &self.journal.task_events[applied..events] {
                let removed = match *event {
                    TaskEvent::Registry(RegistryEvent::Remove { entity }) => {
                        Task5Child::Entity(entity)
                    }
                    TaskEvent::SceneRemove { slot, order } => Task5Child::Scene { slot, order },
                    _ => continue,
                };
                if visited.contains(&removed) {
                    present -= 1;
                }
            }
            tasks.apply_tasks(&self.journal.task_events[applied..events])?;
            applied = events;
            let Some(entity) = tasks.address5_children().nth(present) else {
                break;
            };
            if visited.contains(&entity) {
                return Err("The address5 visits lost their retained constructor order.".to_owned());
            }
            if visited.len() >= initial_children + super::super::request_journal::MAX_TASK_EVENTS {
                return Err(
                    "The common child visits exceed their admitted lifecycle prefix.".to_owned(),
                );
            }
            visited.insert(entity);
            present += 1;
            let entity = match entity {
                Task5Child::Scene { slot, order } => {
                    let environment = self.services.environment();
                    let terrain = self.resources.terrain.mask();
                    let retained = self.services.with_random(|random| {
                        scene.visit_child(
                            (slot, order),
                            random,
                            environment.force_y,
                            environment.waterline,
                            terrain,
                        )
                    })?;
                    if !retained {
                        self.journal.scene_remove(slot, order)?;
                    }
                    continue;
                }
                Task5Child::Entity(entity) => entity,
            };
            let RegistryEntity::Projectile { slot, order } = entity else {
                return Err(
                    "The address5 child has no admitted common projectile identity.".to_owned(),
                );
            };
            let slot = usize::from(slot);
            let mut entry = self
                .projectiles
                .get(slot)
                .copied()
                .flatten()
                .filter(|entry| entry.order == order)
                .ok_or("The common child identity is absent or has a reused physical slot.")?;
            if let Some(mut spark) = entry.fire_spark {
                if entry.common_debris.is_some() {
                    return Err(
                        "The common child has conflicting spark and debris owners.".to_owned()
                    );
                }
                let retired = self
                    .services
                    .with_random(|random| Ok::<_, String>(spark.advance(random)))?;
                if retired {
                    let live = self
                        .state
                        .live_sparks
                        .checked_sub(1)
                        .ok_or("The live spark count is inconsistent.")?;
                    self.journal.remove_projectile(slot, order)?;
                    self.state.live_sparks = live;
                    self.projectiles[slot] = None;
                } else {
                    entry.fire_spark = Some(spark);
                    self.projectiles[slot] = Some(entry);
                }
            } else if let Some(mut debris) = entry.common_debris {
                //Unowned debris may append new sparks or emit its own final
                //effect. Preserve the enclosing source on either success or
                //error; never attribute it to a borrowed actor or another visit.
                let source = (self.weapon, self.packet, self.current_slot);
                self.weapon = usize::MAX;
                self.packet = [0; 11];
                self.current_slot = Some(slot);
                let retired = debris.advance(self);
                (self.weapon, self.packet, self.current_slot) = source;
                let retired = retired?;
                if retired {
                    self.journal.remove_projectile(slot, order)?;
                    self.projectiles[slot] = None;
                } else {
                    entry.common_debris = Some(debris);
                    self.projectiles[slot] = Some(entry);
                }
            } else {
                return Err(
                    "The address5 child has no recovered spark or debris principal.".to_owned(),
                );
            }
            self.finish()?;
        }
        Ok(())
    }
}
