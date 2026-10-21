//!Generic selected class2 uses the SAME55 kernel, without family aliases.
use crate::placed_explosives::{Class2DropWords, CurrentClass2DropHost, deploy_current_class2};
use crate::test_support::Trace;

struct World {
    words: Class2DropWords,
    mode: u32,
    power: i32,
    after: Option<Class2DropWords>,
    events: Trace<u32, 5>,
    fail: bool,
}
impl World {
    fn new() -> Self {
        Self {
            words: Class2DropWords {
                selected_168: 41,
                input_260: 1,
                descriptor_64: 2,
                descriptor_68: 1,
                word_298: 3,
                aim_lock_23c: 99,
                charge_21c: -7,
                uses_258: u32::MAX,
                word_264: 7,
                word_268: 9,
            },
            mode: 2,
            power: 17,
            after: None,
            events: Trace::new(),
            fail: false,
        }
    }
    fn event(&mut self, value: u32) {
        self.events.push(value);
    }
}
impl CurrentClass2DropHost for World {
    type Error = &'static str;
    fn words(&self) -> Result<Class2DropWords, Self::Error> {
        Ok(self.words)
    }
    fn charge_parameters(&self) -> Result<(u32, i32), Self::Error> {
        Ok((self.mode, self.power))
    }
    fn publish_words(&mut self, words: Class2DropWords) -> Result<(), Self::Error> {
        self.event(1);
        self.words = words;
        Ok(())
    }
    fn packet_424090(&self) -> Result<[u32; 11], Self::Error> {
        assert_eq!((self.words.uses_258, self.words.word_264), (0, 1));
        let mut packet = [0; 11];
        packet[0] = self.words.selected_168;
        packet[6] = self.words.charge_21c as u32;
        Ok(packet)
    }
    fn dispatch(&mut self, packet: [u32; 11]) -> Result<(), Self::Error> {
        assert_eq!(packet[0], 41);
        self.event(2);
        if self.fail {
            return Err("constructor");
        }
        if let Some(after) = self.after {
            self.words = after;
        }
        Ok(())
    }
    fn repeat_gate(&mut self, selected: u32, count: u32) -> Result<(), Self::Error> {
        assert_eq!(
            (selected, count),
            (self.words.selected_168, self.words.word_298)
        );
        self.event(3);
        Ok(())
    }
    fn reset_419480(&mut self) -> Result<(), Self::Error> {
        self.event(4);
        Ok(())
    }
}

#[test]
fn current_kind_one_mode_two_retains_actual_power_and_post_constructor_herd_without_placed_alias() {
    let mut world = World::new();
    assert_eq!(deploy_current_class2(&mut world), Ok(true));
    assert_eq!(world.words.charge_21c, (17_i32 << 16) / 100);
    assert_eq!(
        (
            world.words.aim_lock_23c,
            world.words.uses_258,
            world.words.word_264,
            world.words.word_268
        ),
        (0, 0, 1, 3)
    );
    assert_eq!(world.events, [1, 2, 3]);
}
#[test]
fn current_mode_one_and_other_modes_keep_the_exact_literal_or_zero_charge() {
    for (mode, charge) in [(1, 0xccc), (0, 0), (4, 0), (0x10002, 0)] {
        let mut world = World::new();
        world.mode = mode;
        deploy_current_class2(&mut world).unwrap();
        assert_eq!(world.words.charge_21c, charge);
    }
}
#[test]
fn callback_reselection_and_total_rereads_control_repeat_then_reset_in_original_order() {
    let mut world = World::new();
    let mut after = world.words;
    after.word_268 = 1;
    after.selected_168 = 43;
    after.word_298 = 5;
    world.after = Some(after);
    deploy_current_class2(&mut world).unwrap();
    assert_eq!(world.events, [1, 2, 3, 4]);
    let mut world = World::new();
    after.selected_168 = 0;
    world.after = Some(after);
    deploy_current_class2(&mut world).unwrap();
    assert_eq!(world.events, [1, 2, 4]);
}
#[test]
fn absent_admission_is_inert_and_constructor_error_leaves_provisional_stores_for_outer_rollback() {
    let mut world = World::new();
    world.words.input_260 = 0;
    let before = world.words;
    assert_eq!(deploy_current_class2(&mut world), Ok(false));
    assert_eq!(world.words, before);
    assert!(world.events.is_empty());
    world.words.input_260 = 1;
    world.fail = true;
    assert_eq!(deploy_current_class2(&mut world), Err("constructor"));
    assert_eq!(world.words.uses_258, 0);
    assert_eq!(world.events, [1, 2]);
}
