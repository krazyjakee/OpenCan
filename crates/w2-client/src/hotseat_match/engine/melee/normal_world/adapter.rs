use super::*;
use crate::StringErr;
use w2_sim::ground_step::GroundPosition;
use w2_sim::hotseat_match::MATCH_WORMS;
use w2_sim::motion_step::MotionVelocity;

impl MeleeContacts for NormalMeleeContext<'_, '_> {
    type Cursor = usize;
    type Error = String;

    fn begin(&mut self) -> Result<usize, String> {
        Ok(0)
    }

    fn next(&mut self, cursor: &mut usize) -> Result<Option<ContactCandidate>, String> {
        while *cursor < self.candidate_count() {
            let index = *cursor;
            *cursor += 1;
            // Read this physical entry now, after every preceding immediate
            //426/health/motion effect. Preserve holes and registry order.
            if let Some(candidate) = self.candidate(index) {
                return Ok(Some(candidate));
            }
        }
        Ok(None)
    }

    fn hit(&mut self, _source: u32, target: u32, hit: ContactHit) -> Result<(), String> {
        NormalMeleeContext::hit(self, target, hit)
    }

    fn sound(&mut self, source: u32, cue: u32, kind: u32) -> Result<(), String> {
        NormalMeleeContext::sound(self, source, cue, kind)
    }

    fn effect(&mut self, source: u32, position: [i32; 2], resource: u32) -> Result<(), String> {
        NormalMeleeContext::effect(
            self,
            source,
            [
                0x60000,
                position[0],
                position[1],
                0,
                0,
                0,
                0,
                0,
                resource as i32,
                0,
                0x10000,
                0x1999,
            ],
        )
    }
}

/// The normal adapter borrows ROOT's existing movement/contact/terrain/death
/// owner. Views are transient reads of that owner. Pose changes mode through
/// the shared entry tail only when the mode changes; same-mode poses perform
/// only the specified provider clear/enqueue. Thus falling6c does not repeat
/// its launch entry. Resource0 delegates entirely to the common mode entry.
impl NormalMeleeContext<'_, '_> {
    pub(in crate::hotseat_match::engine) fn actor_view(
        &self,
        source: u32,
    ) -> Result<MeleeActorView, String> {
        let slot = actor_slot(source)?;
        let actor = self.services.actor(slot).string_err()?;
        let words = actor.words();
        let landing = words.body.contact.landing;
        Ok(MeleeActorView {
            position: [landing.position.x, landing.position.y],
            velocity: [landing.velocity_x, landing.entry.velocity_y],
            facing: words.body.contact.word_1a0 as i32,
            aim: self.controls.shooting[slot].aim,
            active: !crate::hotseat_match::controls::ready(actor),
            provider_resource: words.provider.current.resource_8,
            pending_damage: actor
                .health()
                .ok_or("The melee actor has no bound health owner.")?
                .pending,
        })
    }

    ///418a80 reads the authoritative actor and emits45caa0 presentation.
    /// It writes no actor/common/input words and draws no RNG. In particular,
    /// it never clears1a8/1ac/1c4/1c8/1cc/1d0. The normal host consumes its
    /// committed presentation path without a second pose cache or clock.
    pub(in crate::hotseat_match::engine) fn actor_update(
        &mut self,
        source: u32,
    ) -> Result<(), String> {
        //418a80 is presentation-only. The committed normal renderer already
        //reads these authoritative actor words; do not invent an input reset,
        //RNG draw, pose cache or rendering clock to represent that observation.
        self.services.actor(actor_slot(source)?).string_err()?;
        Ok(())
    }

    pub(in crate::hotseat_match::engine) fn pose(
        &mut self,
        source: u32,
        mode: u32,
        resource: u32,
        clear: bool,
    ) -> Result<(), String> {
        let slot = actor_slot(source)?;
        let old_mode = self
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .entry
            .word_8c;
        if old_mode != mode {
            self.enter_mode(slot, mode)?;
        }
        if resource != 0 {
            //Virtual18 retains Bat aim; virtual1c appends other melee
            //animations at phase0. Same-mode6c falling never repeats entry.
            let phase = if resource == 0x9d || mode == 0x67 {
                self.controls.shooting[slot].aim as u32
            } else {
                0
            };
            let pose = self.resources.pose(resource, phase)?;
            self.services
                .set_match_provider(slot, clear, &[pose])
                .string_err()?;
        }
        Ok(())
    }

    pub(in crate::hotseat_match::engine) fn position(
        &mut self,
        source: u32,
        position: [i32; 2],
    ) -> Result<(), String> {
        self.services
            .set_position(
                actor_slot(source)?,
                GroundPosition::new(position[0], position[1]),
            )
            .string_err()
    }

    /// Original virtual100 writes only d8/dc, without an implicit f4 wake.
    pub(in crate::hotseat_match::engine) fn velocity(
        &mut self,
        source: u32,
        velocity: [i32; 2],
    ) -> Result<(), String> {
        let slot = actor_slot(source)?;
        let wake = self
            .services
            .actor(slot)
            .string_err()?
            .words()
            .body
            .contact
            .landing
            .wake_f4;
        self.services
            .set_motion(slot, MotionVelocity::new(velocity[0], velocity[1]), wake)
            .string_err()
    }

    pub(in crate::hotseat_match::engine) fn angular_velocity(
        &mut self,
        source: u32,
        velocity: i32,
    ) -> Result<(), String> {
        self.services
            .set_angular_velocity(actor_slot(source)?, velocity)
            .string_err()
    }

    /// Draw the four113c values using MeleeTrail, then consume45c920 now.
    pub(in crate::hotseat_match::engine) fn trail(
        &mut self,
        source: u32,
        position: [i32; 2],
        punch: bool,
    ) -> Result<(), String> {
        let trail = self.services.with_random(|random| {
            Ok::<_, String>(if punch {
                MeleeTrail::fire_punch(position, random)
            } else {
                MeleeTrail::kamikaze(position, random)
            })
        })?;
        NormalMeleeContext::effect(self, source, trail.words())
    }

    /// Read current roster health AFTER blast,419f60(current,1) if nonzero,
    /// obituary418bc0, entry84, remove physical actor and settle its action.
    pub(in crate::hotseat_match::engine) fn eliminate_actor(
        &mut self,
        source: u32,
    ) -> Result<(), String> {
        NormalMeleeContext::eliminate(self, actor_slot(source)?)
    }

    /// DragonBall terminal45c920 request:60000,x,y,0,0,0,0,0,1f8,0,10000,1999.
    pub(in crate::hotseat_match::engine) fn dragon_terminal_effect(
        &mut self,
        source: u32,
        position: [i32; 2],
    ) -> Result<(), String> {
        MeleeContacts::effect(self, source, position, 0x1f8)
    }

    ///45caa0(kind5,position), then45cce0 on a surviving task visit.
    pub(in crate::hotseat_match::engine) fn dragon_update(
        &mut self,
        source: u32,
        _position: [i32; 2],
    ) -> Result<(), String> {
        //The same ordered task retains its just-written position/phase. ROOT
        //publishes that task to the existing renderer after transaction commit.
        self.owner_slot(source)?;
        Ok(())
    }
}

fn actor_slot(source: u32) -> Result<usize, String> {
    if source < MATCH_WORMS as u32 {
        Ok(source as usize)
    } else {
        Err("A melee actor operation cannot target a child task identity.".to_owned())
    }
}
