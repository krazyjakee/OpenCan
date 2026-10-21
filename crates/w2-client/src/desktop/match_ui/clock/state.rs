//!Immutable observations only. Unknown authoritative operands stay unknown;
//!the original conjunction can still be false without knowing every operand.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClockControls {
    pub(crate) controls_ended: Option<u32>,
    pub(crate) shooting_acknowledgement: Option<u32>,
    pub(crate) retreat_countdown: Option<i32>,
    pub(crate) current_actor: Option<[u32; 2]>,
    pub(crate) input_block: Option<u32>,
    pub(crate) roster_guard: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Eligibility {
    Enabled,
    Disabled,
    Unavailable,
}

impl ClockControls {
    fn eligibility(self) -> Eligibility {
        let terms = [
            self.controls_ended.map(|word| word == 0),
            self.shooting_acknowledgement.map(|word| word == 0),
            self.retreat_countdown.map(|word| word == 0),
            self.current_actor.map(|actor| actor[0] != 0),
            self.input_block.map(|word| word == 0),
            self.roster_guard.map(|word| word == 0),
        ];
        if terms.contains(&Some(false)) {
            Eligibility::Disabled
        } else if terms.iter().all(|term| *term == Some(true)) {
            Eligibility::Enabled
        } else {
            Eligibility::Unavailable
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ClockState {
    pub(crate) owner: Option<[u32; 2]>,
    pub(crate) milliseconds: i32,
    pub(crate) controls: ClockControls,
}

impl ClockState {
    pub(crate) fn observed(
        owner: Option<[u32; 2]>,
        milliseconds: i32,
        controls: ClockControls,
    ) -> Self {
        Self {
            owner,
            milliseconds,
            controls,
        }
    }

    pub(crate) fn milliseconds(self) -> Option<i32> {
        self.owner
            .filter(|owner| owner[0] != 0)
            .map(|_| self.milliseconds)
    }

    pub(crate) fn selector(self) -> Result<Option<u8>, &'static str> {
        if self.milliseconds().is_none() {
            return Ok(None);
        }
        if self.milliseconds == 0 {
            return Ok(Some(24));
        }
        //The native IDIV is signed and truncates toward zero, including a
        //negative timer. Test the quotient low bit, not elapsed/painter time.
        // Reduce flashing keeps the steady font; the seconds remain.
        let flash = !crate::comfort_flag::flashing_reduced()
            && self.milliseconds <= 5000
            && (self.milliseconds / 250) & 1 != 0;
        match self.controls.eligibility() {
            Eligibility::Enabled => Ok(Some(if flash { 24 } else { 25 })),
            Eligibility::Disabled => Ok(Some(if flash { 26 } else { 27 })),
            Eligibility::Unavailable => Err(
                "Original nonzero clock font needs an unavailable committed controller operand.",
            ),
        }
    }
}
