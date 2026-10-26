//! Discrete classic gestures. Simulation choices keep tick/epoch/receipt order;
//! presentation gestures are consumed by the desktop before runtime admission.
use super::{Binding, Control};
use w2_platform::controller::GameButton;
use w2_ui::{Key, PointerButton};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Shortcut {
    Fuse1,
    Fuse2,
    Fuse3,
    Fuse4,
    Fuse5,
    Category1,
    Category2,
    Category3,
    Category4,
    Category5,
    Category6,
    Category7,
    Category8,
    Category9,
    Category10,
    Category11,
    Category12,
    CycleWorm,
    AttachedWeapon,
    PlacementLeft,
    PlacementRight,
    WeaponMenu,
    CenterWorm,
    CycleNames,
    Chat,
    ///Appended so recorded and saved shortcut codes keep their identities.
    ///Retired: detail is fixed at the maximum, so it is never bound or shown.
    CycleDetail,
}

impl Shortcut {
    pub const ALL: [Self; 26] = [
        Self::Fuse1,
        Self::Fuse2,
        Self::Fuse3,
        Self::Fuse4,
        Self::Fuse5,
        Self::Category1,
        Self::Category2,
        Self::Category3,
        Self::Category4,
        Self::Category5,
        Self::Category6,
        Self::Category7,
        Self::Category8,
        Self::Category9,
        Self::Category10,
        Self::Category11,
        Self::Category12,
        Self::CycleWorm,
        Self::AttachedWeapon,
        Self::PlacementLeft,
        Self::PlacementRight,
        Self::WeaponMenu,
        Self::CenterWorm,
        Self::CycleNames,
        Self::Chat,
        Self::CycleDetail,
    ];

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(usize::from(code)).copied()
    }

    /// Shown in the controls settings and bindable.
    pub const fn remappable(self) -> bool {
        !matches!(self, Self::CycleDetail)
    }

    pub const fn gameplay(self) -> bool {
        (self as u8) <= Self::PlacementRight as u8
    }

    pub const fn fuse(self) -> Option<u8> {
        let code = self as u8;
        if code <= Self::Fuse5 as u8 {
            Some(code)
        } else {
            None
        }
    }

    pub const fn category(self) -> Option<u32> {
        let code = self as u8;
        if code >= Self::Category1 as u8 && code <= Self::Category12 as u8 {
            Some((code - Self::Category1 as u8 + 1) as u32)
        } else {
            None
        }
    }

    pub fn label(self) -> String {
        if let Some(fuse) = self.fuse() {
            return format!("Number {}: fuse / animal count", fuse + 1);
        }
        if let Some(category) = self.category() {
            return format!("Next weapon in F{category} category");
        }
        match self {
            Self::CycleWorm => "Select next worm".into(),
            Self::AttachedWeapon => "Jump / use attached secondary weapon".into(),
            Self::PlacementLeft => "Girder rotation / strike direction left".into(),
            Self::PlacementRight => "Girder rotation / strike direction right".into(),
            Self::WeaponMenu => "Open / close weapon panel".into(),
            Self::CenterWorm => "Center active worm".into(),
            Self::CycleNames => "Cycle worm labels".into(),
            Self::Chat => "Open / close chat".into(),
            Self::CycleDetail => "Cycle visual detail".into(),
            _ => unreachable!("fuse and category labels returned above"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShortcutBindings {
    pub keys: [Option<Key>; 26],
    pub mouse: [Option<PointerButton>; 26],
    pub pads: [Option<GameButton>; 26],
}

impl ShortcutBindings {
    pub fn classic() -> Self {
        let mut bindings = Self::default();
        let keys = [
            Key::Num1,
            Key::Num2,
            Key::Num3,
            Key::Num4,
            Key::Num5,
            Key::F1,
            Key::F2,
            Key::F3,
            Key::F4,
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
            Key::F12,
        ];
        for (slot, key) in bindings.keys.iter_mut().zip(keys) {
            *slot = Some(key);
        }
        bindings.keys[Shortcut::CycleWorm as usize] = Some(Key::Tab);
        bindings.keys[Shortcut::AttachedWeapon as usize] = Some(Key::Enter);
        bindings.mouse[Shortcut::WeaponMenu as usize] = Some(PointerButton::Secondary);
        bindings.keys[Shortcut::CenterWorm as usize] = Some(Key::Home);
        bindings.keys[Shortcut::CycleNames as usize] = Some(Key::Delete);
        bindings.keys[Shortcut::Chat as usize] = Some(Key::Backtick);
        bindings
    }

    pub fn lookup(&self, binding: Binding) -> Option<Shortcut> {
        Shortcut::ALL.into_iter().find(|shortcut| {
            let index = *shortcut as usize;
            match binding {
                Binding::Key(key) => self.keys[index] == Some(key),
                Binding::Mouse(button) => self.mouse[index] == Some(button),
                Binding::Pad(button) => self.pads[index] == Some(button),
            }
        })
    }

    pub fn bind(&mut self, shortcut: Shortcut, binding: Binding) -> Result<(), &'static str> {
        if !shortcut.remappable() {
            return Err("Visual detail is fixed at the maximum.");
        }
        match binding {
            Binding::Key(Key::Escape) | Binding::Pad(GameButton::Select) => {
                return Err("Escape and controller Select remain navigation/cancel controls.");
            }
            Binding::Key(Key::Tab) if shortcut != Shortcut::CycleWorm => {
                return Err("Tab is reserved for navigation or selecting a worm.");
            }
            Binding::Key(Key::Enter) if shortcut != Shortcut::AttachedWeapon => {
                return Err("Return is reserved for jump, attached use or navigation.");
            }
            _ => {}
        }
        if self.lookup(binding).is_some_and(|other| other != shortcut) {
            return Err("That input is assigned to another shortcut.");
        }
        let index = shortcut as usize;
        match binding {
            Binding::Key(key) => self.keys[index] = Some(key),
            Binding::Mouse(button) => self.mouse[index] = Some(button),
            Binding::Pad(button) => self.pads[index] = Some(button),
        }
        Ok(())
    }

    pub fn unbind_all(&mut self, shortcut: Shortcut) {
        let index = shortcut as usize;
        self.keys[index] = None;
        self.mouse[index] = None;
        self.pads[index] = None;
    }

    pub fn bindings(&self, shortcut: Shortcut) -> impl Iterator<Item = Binding> + '_ {
        let index = shortcut as usize;
        self.keys[index]
            .map(Binding::Key)
            .into_iter()
            .chain(self.mouse[index].map(Binding::Mouse))
            .chain(self.pads[index].map(Binding::Pad))
    }
}

///Classic navigation keys belong to gameplay only while Control worm owns
///the world. A focused menu/editor still receives normal Return and Tab.
pub(super) fn classic_keys(keys: &mut [Key; 14]) {
    keys[Control::WalkLeft as usize] = Key::ArrowLeft;
    keys[Control::WalkRight as usize] = Key::ArrowRight;
    keys[Control::Backflip as usize] = Key::Backspace;
}
