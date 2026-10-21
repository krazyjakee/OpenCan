/// Exact actor words read/written by421f70 and the rope branch of422d30.
/// Unknown meanings retain their offsets; none is advertised as rope length,
/// a collision anchor, ammunition or a physical segment count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeWords {
    pub word_224: i32,
    pub word_228: i32,
    pub word_22c: i32,
    pub word_230: i32,
    pub word_234: i32,
    pub word_238: i32,
    pub word_23c: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RopeEntryInput {
    pub aim_220: i32,
    pub facing_1a0: i32,
    /// MOVSX byte[context+9d1e], not an unsigned stock or WEP descriptor.
    pub repeat_setting: i8,
}

///Exactly one original scalar store. Unchanged projected words must never
///overwrite intervening common entry/receiver/reset changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeField {
    Word224,
    Word228,
    Word22c,
    Word230,
    Word238,
    Word23c,
}

/// Immediate borrowed owner operations, in original call order. The enclosing
/// match stages host requests/provider/controller alongside RopeWords. An error
/// must discard that whole outer transaction; this child only stages its words.
pub trait RopeEntryHost {
    type Error;
    /// Provider virtual14 followed by virtual18(171, unreflected aim).
    fn provider(&mut self, resource: u32, aim: i32) -> Result<(), Self::Error>;
    /// Exact45bf10: set shared a77c only when a780 and a788 are both zero.
    fn request_turn_busy(&mut self) -> Result<(), Self::Error>;
    fn publish_word(&mut self, field: RopeField, value: i32) -> Result<(), Self::Error>;
    ///45c000(source,36,3,10000,10000,0), without a random draw.
    fn firing_sound(&mut self) -> Result<(), Self::Error>;
}

pub trait RopeAirborneHost: RopeEntryHost {
    ///422d30 calls45bee0 before45bf10 and any shot-word stores.
    fn stop_sound(&mut self) -> Result<(), Self::Error>;
}

///421f70. This is called after the common4194f0 transition into mode70;
/// it neither repeats that transition nor advances the provider/actor prefix.
pub fn enter_rope<H: RopeEntryHost>(
    words: &mut RopeWords,
    input: RopeEntryInput,
    host: &mut H,
) -> Result<(), H::Error> {
    let mut next = *words;
    host.provider(super::ENTRY_RESOURCE, input.aim_220)?;
    start_shot(&mut next, input, host)?;
    next.word_23c = 0;
    host.publish_word(RopeField::Word23c, 0)?;
    *words = next;
    Ok(())
}

///422d30 kind4/subkind5, after its caller has proved actor5a!=0,
/// actor260!=0 and the selected descriptor. The branch does NOT re-enter70,
/// clear the provider or reset23c. False leaves every host/actor word alone.
pub fn refire_airborne<H: RopeAirborneHost>(
    words: &mut RopeWords,
    input: RopeEntryInput,
    host: &mut H,
) -> Result<bool, H::Error> {
    if words.word_22c != 0 || words.word_224 != 0 {
        return Ok(false);
    }
    let mut next = *words;
    host.stop_sound()?;
    start_shot(&mut next, input, host)?;
    *words = next;
    Ok(true)
}

fn start_shot<H: RopeEntryHost>(
    words: &mut RopeWords,
    input: RopeEntryInput,
    host: &mut H,
) -> Result<(), H::Error> {
    //Native SUB wraps before signed division. IDIV/2 truncates toward zero.
    let direction = if input.facing_1a0 < 0 {
        0x20000_i32.wrapping_sub(input.aim_220)
    } else {
        input.aim_220
    };
    host.request_turn_busy()?;
    if words.word_224 == 0 {
        let setting = i32::from(input.repeat_setting);
        words.word_228 = if setting >= 0 { setting + 1 } else { setting };
        host.publish_word(RopeField::Word228, words.word_228)?;
    }
    words.word_230 = 0;
    words.word_238 = direction / 2;
    words.word_22c = 1;
    host.publish_word(RopeField::Word230, 0)?;
    host.publish_word(RopeField::Word238, words.word_238)?;
    host.publish_word(RopeField::Word22c, 1)?;
    host.firing_sound()
}

impl RopeWords {
    ///417ea0 explicit constructor stores, independent of any WEP field.
    pub const fn new() -> Self {
        Self {
            word_224: 0,
            word_228: 0,
            word_22c: 0,
            word_230: 0,
            word_234: 420,
            word_238: 0,
            word_23c: 0,
        }
    }

    ///A scalar operation/oracle projection, including existing actor words.
    ///The normal owner retains224/228/22c in movement and includes only the
    ///five additional RopeState words once in its existing canonical state.
    pub const fn canonical_words(self) -> [u32; 7] {
        [
            self.word_224 as u32,
            self.word_228 as u32,
            self.word_22c as u32,
            self.word_230 as u32,
            self.word_234 as u32,
            self.word_238 as u32,
            self.word_23c as u32,
        ]
    }
    ///422030, the complete42-byte principal. The flying-head prefix owns
    ///22c; this principal contains no423b70 call or weapon-drop admission.
    pub const fn principal_mode(self, selected_168: u32) -> Option<u32> {
        if self.word_22c != 0 {
            None
        } else if selected_168 != 0 {
            Some(0x67)
        } else {
            Some(0x65)
        }
    }

    ///422060 emits remaining-shot text only for a strictly positive signed
    /// setting. Negative/zero settings do not acquire invented HUD semantics.
    pub const fn remaining_shot_text(self, repeat_setting: i8) -> Option<i32> {
        if repeat_setting > 0 {
            Some(self.word_228)
        } else {
            None
        }
    }
}

impl Default for RopeWords {
    fn default() -> Self {
        Self::new()
    }
}
