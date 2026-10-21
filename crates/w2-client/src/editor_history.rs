//! Bounded complete-snapshot undo/redo shared by every editor.
//!
//! Each stack keeps at most `LIMIT` snapshots and drops the oldest first. A
//! new change discards redo. Editors with an extra memory budget evict more
//! old snapshots through [`History::evict_oldest_while`].
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct History<T, const LIMIT: usize> {
    undo: VecDeque<T>,
    redo: VecDeque<T>,
}

impl<T, const LIMIT: usize> Default for History<T, LIMIT> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
        }
    }
}

fn push_bounded<T, const LIMIT: usize>(stack: &mut VecDeque<T>, snapshot: T) {
    stack.push_back(snapshot);
    while stack.len() > LIMIT {
        stack.pop_front();
    }
}

fn step<T, const LIMIT: usize>(
    from: &mut VecDeque<T>,
    to: &mut VecDeque<T>,
    current: &mut T,
) -> bool {
    let Some(snapshot) = from.pop_back() else {
        return false;
    };
    push_bounded::<T, LIMIT>(to, std::mem::replace(current, snapshot));
    true
}

impl<T, const LIMIT: usize> History<T, LIMIT> {
    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
    /// Record the state an accepted change replaced; the new branch drops redo.
    pub(crate) fn push(&mut self, before: T) {
        push_bounded::<T, LIMIT>(&mut self.undo, before);
        self.redo.clear();
    }
    /// Install `next` as one undoable change. An unchanged state records
    /// nothing and keeps `current`; returns whether anything changed.
    pub(crate) fn commit(&mut self, current: &mut T, next: T) -> bool
    where
        T: PartialEq,
    {
        if *current == next {
            return false;
        }
        self.push(std::mem::replace(current, next));
        true
    }
    pub(crate) fn undo(&mut self, current: &mut T) -> bool {
        step::<T, LIMIT>(&mut self.undo, &mut self.redo, current)
    }
    pub(crate) fn redo(&mut self, current: &mut T) -> bool {
        step::<T, LIMIT>(&mut self.redo, &mut self.undo, current)
    }
    /// Drop the oldest snapshots of each stack while `over_budget` holds.
    pub(crate) fn evict_oldest_while(&mut self, mut over_budget: impl FnMut(&VecDeque<T>) -> bool) {
        for stack in [&mut self.undo, &mut self.redo] {
            while !stack.is_empty() && over_budget(stack) {
                stack.pop_front();
            }
        }
    }
}
