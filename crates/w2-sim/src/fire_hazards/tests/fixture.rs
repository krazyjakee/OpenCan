//! Fixed storage; service observations never claim a second normal simulator.
use super::*;
use crate::test_support::Trace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visit {
    Activity,
    Contact(usize),
    Construct,
    Particle(i32),
    Effect(u32),
    Notice,
    Stamp(FireMaskTier),
    Blast,
}

pub struct Host {
    pub random: GameRandomStreams,
    pub log: Trace<Visit, 128>,
    pub floor: Option<i32>,
    pub wall: Option<i32>,
    pub all_solid: bool,
    pub waterline: i32,
    pub draw_visuals: bool,
    pub particles: usize,
    pub frame: i32,
    pub live: i32,
    pub serial: u32,
    pub children: Trace<FlameState, 16>,
    pub refuse: bool,
    pub candidates: [Option<FireCandidate>; 4],
    pub hits: Trace<(usize, FireHit), 8>,
    pub queries: Trace<(i32, i32), 128>,
    pub stamps: Trace<(FireMaskTier, i32, i32), 8>,
    pub wind: i32,
    pub gravity: i32,
    pub ignite_oil: bool,
}
impl Host {
    pub fn new() -> Self {
        Self {
            random: GameRandomStreams::new(7),
            log: Trace::new(),
            floor: Some(21),
            wall: None,
            all_solid: false,
            waterline: 896,
            draw_visuals: true,
            particles: 0,
            frame: 1,
            live: 1,
            serial: 10,
            children: Trace::new(),
            refuse: false,
            candidates: [None; 4],
            hits: Trace::new(),
            queries: Trace::new(),
            stamps: Trace::new(),
            wind: 0,
            gravity: 0,
            ignite_oil: false,
        }
    }
    pub fn push(&mut self, visit: Visit) {
        self.log.push(visit);
    }
    pub fn clear_visit(&mut self) {
        self.log.clear();
        self.queries.clear();
        self.hits.clear();
        self.stamps.clear();
    }
}
impl FireWorld for Host {
    type Error = FixedDivError;
    fn random(&mut self, stream: GameRandomStream) -> u32 {
        self.random.next_u32(stream)
    }
    fn gravity(&self) -> i32 {
        self.gravity
    }
    fn wind(&self) -> i32 {
        self.wind
    }
    fn ground_solid(&mut self, x: i32, y: i32) -> Result<bool, Self::Error> {
        self.queries.push((x, y));
        Ok(self.all_solid
            || self.floor.is_some_and(|floor| y >= floor)
            || self.wall.is_some_and(|wall| x >= wall))
    }
    fn retirement_solid(&mut self, _: i32, _: i32) -> Result<bool, Self::Error> {
        Ok(false)
    }
    fn retirement_line(&self) -> i32 {
        self.waterline
    }
    fn frame_counter(&self) -> i32 {
        self.frame
    }
    fn live_flames(&self) -> i32 {
        self.live
    }
    fn candidate_count(&self) -> usize {
        self.candidates.len()
    }
    fn candidate(&self, index: usize) -> Option<FireCandidate> {
        self.candidates[index]
    }
    fn contact(
        &mut self,
        current: &mut FlameState,
        key: usize,
        hit: FireHit,
    ) -> Result<(), Self::Error> {
        self.hits.push((key, hit));
        self.push(Visit::Contact(key));
        if self.ignite_oil {
            let index = self
                .candidates
                .iter()
                .position(|c| c.is_some_and(|c| c.key == key))
                .unwrap();
            let oil = self.candidates[index].take().unwrap();
            self.ignite_oil = false;
            emit_oil_ignition(oil.position, Some(current), self)?;
        }
        Ok(())
    }
    fn construct(&mut self, seed: FlameSeed) -> Result<bool, Self::Error> {
        self.push(Visit::Construct);
        if self.refuse {
            return Ok(false);
        }
        let state = FlameState::construct(seed, self.serial, &mut self.random)?;
        self.serial = self.serial.wrapping_add(1);
        self.live = self.live.wrapping_add(1);
        self.children.push(state);
        Ok(true)
    }
    fn blast(
        &mut self,
        current: Option<&mut FlameState>,
        blast: FireBlast,
    ) -> Result<(), Self::Error> {
        self.push(Visit::Blast);
        if let Some(current) = current {
            current.receive_blast(blast.power, blast.position)?;
        }
        for child in self.children.iter_mut() {
            child.receive_blast(blast.power, blast.position)?;
        }
        Ok(())
    }
    fn stamp(&mut self, tier: FireMaskTier, x: i32, y: i32) -> Result<(), Self::Error> {
        self.stamps.push((tier, x, y));
        self.push(Visit::Stamp(tier));
        Ok(())
    }
    fn activity(&mut self) {
        self.push(Visit::Activity);
    }
    fn particle(&mut self, particle: FireParticle) {
        if self.draw_visuals {
            self.particles += 1;
        }
        self.push(Visit::Particle(particle.words[5]));
    }
    fn effect(&mut self, effect: FireEffect) {
        self.push(Visit::Effect(effect.words[0]));
    }
    fn position_notice(&mut self, source: u32, _: GroundPosition) {
        assert_eq!(source, 6);
        self.push(Visit::Notice);
    }
}

pub fn flame() -> FlameState {
    FlameState::construct(
        FlameSeed {
            words: [10 << 16, 20 << 16, -7, 7, 0, 8, 1, 1000, 20, 1],
        },
        9,
        &mut GameRandomStreams::new(3),
    )
    .unwrap()
}
