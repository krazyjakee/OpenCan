//! Widget identity, paint layers and per-context retained state.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(u64);
impl Id {
    pub const NULL: Self = Self(0);
    pub fn new(value: impl Hash) -> Self {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        value.hash(&mut h);
        Self(h.finish().max(1))
    }
    pub fn with(self, value: impl Hash) -> Self {
        Self::new((self.0, value))
    }
    pub fn value(self) -> u64 {
        self.0
    }
    pub fn accesskit_id(self) -> accesskit::NodeId {
        accesskit::NodeId(self.0)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Order {
    Background,
    #[default]
    Middle,
    Foreground,
    Tooltip,
    Debug,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LayerId {
    pub order: Order,
    pub id: Id,
}
impl LayerId {
    pub fn new(order: Order, id: Id) -> Self {
        Self { order, id }
    }
    pub fn background() -> Self {
        Self::new(Order::Background, Id::NULL)
    }
}

#[derive(Default)]
pub struct IdTypeMap {
    values: HashMap<(Id, TypeId), Box<dyn Any + Send + Sync>>,
}
impl IdTypeMap {
    pub fn insert_temp<T: Any + Send + Sync>(&mut self, id: Id, value: T) {
        self.values.insert((id, TypeId::of::<T>()), Box::new(value));
    }
    pub fn get_temp<T: Any + Clone + Send + Sync>(&self, id: Id) -> Option<T> {
        self.values
            .get(&(id, TypeId::of::<T>()))
            .and_then(|v| v.downcast_ref())
            .cloned()
    }
    pub fn get_temp_mut_or_default<T: Any + Default + Send + Sync>(&mut self, id: Id) -> &mut T {
        self.values
            .entry((id, TypeId::of::<T>()))
            .or_insert_with(|| Box::<T>::default())
            .downcast_mut()
            .expect("type-keyed UI state")
    }
    pub fn remove<T: Any>(&mut self, id: Id) {
        self.values.remove(&(id, TypeId::of::<T>()));
    }
}
#[derive(Default)]
pub struct Memory {
    pub(crate) areas: HashMap<Id, Rect>,
    pub(crate) focused: Option<Id>,
    pub(crate) previous: Option<Id>,
    pub(crate) modal: Option<LayerId>,
    pub(crate) focusable: Vec<Id>,
    pub(crate) previous_focusable: Vec<Id>,
    pub(crate) filter: EventFilter,
}
impl Memory {
    pub fn set_area_rect(&mut self, id: Id, rect: Rect) {
        self.areas.insert(id, rect);
    }
    pub fn area_rect(&self, id: Id) -> Option<Rect> {
        self.areas.get(&id).copied()
    }
    pub fn focused(&self) -> Option<Id> {
        self.focused
    }
    pub fn request_focus(&mut self, id: Id) {
        self.focused = Some(id);
    }
    pub fn surrender_focus(&mut self, id: Id) {
        if self.focused == Some(id) {
            self.focused = None;
        }
    }
    pub fn had_focus_last_frame(&self, id: Id) -> bool {
        self.previous == Some(id)
    }
    pub fn top_modal_layer(&self) -> Option<LayerId> {
        self.modal
    }
    pub fn set_focus_lock_filter(&mut self, id: Id, filter: EventFilter) {
        if self.focused == Some(id) {
            self.filter = filter;
        }
    }
    pub fn move_focus(&mut self, direction: FocusDirection) {
        if direction == FocusDirection::None {
            return;
        }
        let entries = if self.previous_focusable.is_empty() {
            &self.focusable
        } else {
            &self.previous_focusable
        };
        if entries.is_empty() {
            return;
        }
        let backwards = matches!(
            direction,
            FocusDirection::Previous | FocusDirection::Left | FocusDirection::Up
        );
        let next = match self
            .focused
            .and_then(|id| entries.iter().position(|i| *i == id))
        {
            Some(i) if backwards => (i + entries.len() - 1) % entries.len(),
            Some(i) => (i + 1) % entries.len(),
            None if backwards => entries.len() - 1,
            None => 0,
        };
        self.focused = Some(entries[next]);
    }
}
