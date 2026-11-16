//! Presentation owner for the original camera target collectors and manual quiet.
//! No actor, task, input, timer, RNG or replay state is written here.
use super::MatchCore;
use crate::hotseat_match::runtime::presentation::environment::CameraView;
mod fit;
use crate::StringErr;
use crate::interpolation::{PositionHistory, WorldPosition};
use w2_sim::ground_step::GroundPosition;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Bounds {
    fn from_words(words: [u32; 5]) -> Option<Self> {
        (words[0] != 0).then_some(Self {
            left: words[1] as i32,
            top: words[2] as i32,
            right: words[3] as i32,
            bottom: words[4] as i32,
        })
    }
    fn midpoint(self) -> GroundPosition {
        //428cb6..428cdc uses signed truncation after wrapping addition.
        GroundPosition::new(
            self.left.wrapping_add(self.right) / 2,
            self.top.wrapping_add(self.bottom) / 2,
        )
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Subject {
    Primary,
    Secondary(u8),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Follow {
    pub enabled: bool,
    quiet: u32,
    cursor: i32,
    last_counter: u32,
    subject: Option<Subject>,
    position: GroundPosition,
    history: PositionHistory,
    view: CameraView,
    draw_view: CameraView,
    surface: [i32; 2],
    next_cut: bool,
    pub diagnostic: Option<String>,
    #[cfg(test)]
    capture: bool,
    #[cfg(test)]
    record: Option<(Vec<i64>, Vec<u32>)>,
}
impl Default for Follow {
    fn default() -> Self {
        let position = GroundPosition::new(960 << 16, 348 << 16);
        Self {
            enabled: true,
            quiet: 1,
            cursor: -1,
            last_counter: u32::MAX,
            subject: None,
            position,
            history: PositionHistory::new(position),
            view: CameraView {
                words: [position.x, position.y, 0, 256 << 16],
            },
            draw_view: CameraView {
                words: [position.x, position.y, 0, 256 << 16],
            },
            surface: [640, 480],
            next_cut: true,
            diagnostic: None,
            #[cfg(test)]
            capture: false,
            #[cfg(test)]
            record: None,
        }
    }
}
impl Follow {
    ///Actual45cb50 then45cba0. The secondary cursor limits its scan until
    ///50 wrapping accepted-counter increments; primary never advances it.
    fn select(
        &mut self,
        primary: [u32; 5],
        secondary: [[u32; 5]; 14],
        counter: u32,
    ) -> Option<(Subject, Bounds)> {
        if self.quiet != 0 {
            self.quiet = self.quiet.wrapping_sub(1);
            return None;
        }
        if let Some(bounds) = Bounds::from_words(primary) {
            return Some((Subject::Primary, bounds));
        }
        if self.cursor < 0 || counter.wrapping_sub(self.last_counter) >= 50 {
            self.last_counter = counter;
            self.cursor = 13;
        }
        for (index, words) in secondary
            .into_iter()
            .enumerate()
            .take((self.cursor.clamp(-1, 13) + 1) as usize)
        {
            if let Some(bounds) = Bounds::from_words(words) {
                self.cursor = index as i32;
                self.last_counter = counter;
                return Some((Subject::Secondary(index as u8), bounds));
            }
        }
        None
    }

    ///30b8: a manual move holds the follow back for this many more visits.
    pub fn quiet(&self) -> bool {
        self.quiet != 0
    }

    pub fn clear_quiet(&mut self) {
        self.quiet = 0;
    }

    pub fn manual(&mut self, position: GroundPosition) {
        self.quiet = 100;
        self.subject = None;
        self.position = position;
        self.view.words[0] = position.x;
        self.view.words[1] = position.y;
        self.draw_view.words[0] = position.x;
        self.draw_view.words[1] = position.y;
        self.history.commit(position, true);
    }

    pub fn sample(&self, fraction: f64) -> WorldPosition {
        self.history.sample(fraction)
    }

    pub fn snap(&mut self) {
        self.history.snap();
        self.next_cut = true;
    }

    pub fn surface(&mut self, size: [i32; 2]) {
        if size.iter().all(|value| (1..=8192).contains(value)) {
            self.surface = size;
        }
    }

    ///Before412000 child3ed traversal, inside the existing base checkpoint.
    ///Any unsupported numeric view keeps its previous framing and cannot
    ///reject or alter a successfully admitted gameplay/base transaction.
    pub fn before_children(&mut self, core: &MatchCore) {
        let (primary, secondary) = Self::regions(core);
        let counter = core.movement().accepted_counter();
        let world = core.camera_world_bounds();
        #[cfg(test)]
        let input = self
            .capture
            .then(|| self.numeric_input(primary, secondary, counter, self.surface, world));
        match self.step(primary, secondary, counter, self.surface, world) {
            Ok((_view, _draw)) => {
                if let Some(context) = core.actor_camera_context_diagnostic() {
                    self.diagnostic = Some(context.to_owned());
                }
                #[cfg(test)]
                if let Some(input) = input {
                    self.record = Some((input, self.numeric_output(_view, _draw)));
                }
            }
            Err(error) => {
                self.diagnostic = Some(error);
            }
        }
    }

    fn step(
        &mut self,
        primary: [u32; 5],
        secondary: [[u32; 5]; 14],
        counter: u32,
        surface: [i32; 2],
        world: [i32; 4],
    ) -> Result<([i32; 4], [i32; 4]), String> {
        let mut next = self.clone();
        let selected = next.select(primary, secondary, counter);
        let mut view = self.view;
        if let Some((subject, bounds)) = selected {
            if subject == Subject::Primary {
                let midpoint = bounds.midpoint();
                view.set_position([midpoint.x, midpoint.y, 0]);
            }
            let inner = surface.map(|word| word.wrapping_mul(4) / 8);
            fit::region(&mut view, inner, bounds, 0)?;
        }
        view.set_position([view.words[0], view.words[1], 0]);
        let mut draw = Self::ease_draw(self.draw_view, view);
        if !view.fit(surface, world, 0).string_err()?
            || !draw.fit(surface, world, 0).string_err()?
        {
            return Err("The original camera plane is ineligible.".to_owned());
        }
        let position = GroundPosition::new(draw.words[0], draw.words[1]);
        let subject = selected.map(|(subject, _)| subject);
        next.history
            .commit(position, next.next_cut || next.subject != subject);
        next.position = position;
        next.view = view;
        next.draw_view = draw;
        next.subject = subject;
        next.next_cut = false;
        next.diagnostic = None;
        *self = next;
        Ok((view.words, draw.words))
    }

    ///410240 retains the draw view: floor each target to an integer world
    ///pixel, blend X/Y by the exact fixed words, and snap signed differences
    ///below3333. Depth uses its distinct coefficients; distance is retained.
    fn ease_draw(mut draw: CameraView, target: CameraView) -> CameraView {
        use w2_sim::fixed_word::fixed_mul;
        for (axis, old_weight, new_weight) in [
            (0, 0xcccc, 0x3333),
            (1, 0xcccc, 0x3333),
            (2, 0xe666, 0x1999),
        ] {
            let target = target.words[axis] & !0xffff;
            let blended =
                fixed_mul(draw.words[axis], old_weight).wrapping_add(fixed_mul(target, new_weight));
            draw.words[axis] = if target.wrapping_sub(blended).wrapping_abs() < 0x3333 {
                target
            } else {
                blended
            };
        }
        draw
    }

    #[cfg(test)]
    fn numeric_input(
        &self,
        primary: [u32; 5],
        secondary: [[u32; 5]; 14],
        counter: u32,
        surface: [i32; 2],
        world: [i32; 4],
    ) -> Vec<i64> {
        let mut words = self.view.words.map(i64::from).to_vec();
        words.extend([
            i64::from(self.quiet),
            i64::from(self.cursor),
            i64::from(self.last_counter),
            i64::from(counter),
        ]);
        words.extend(primary.map(i64::from));
        words.extend(secondary.into_iter().flatten().map(i64::from));
        words.extend(world.map(i64::from));
        words.extend(surface.map(i64::from));
        words.extend(self.draw_view.words.map(i64::from));
        words
    }

    #[cfg(test)]
    fn numeric_output(&self, view: [i32; 4], draw: [i32; 4]) -> Vec<u32> {
        let mut words = vec![self.quiet, self.cursor as u32, self.last_counter];
        words.extend(view.map(|word| word as u32));
        words.extend(draw.map(|word| word as u32));
        words.push(match self.subject {
            None => 0,
            Some(Subject::Primary) => 1,
            Some(Subject::Secondary(group)) => 2 + u32::from(group),
        });
        words
    }

    fn merge_region(mut first: [u32; 5], second: [u32; 5]) -> [u32; 5] {
        if first[0] == 0 {
            return second;
        }
        if second[0] == 0 {
            return first;
        }
        for index in [1, 2] {
            first[index] = (first[index] as i32).min(second[index] as i32) as u32;
        }
        for index in [3, 4] {
            first[index] = (first[index] as i32).max(second[index] as i32) as u32;
        }
        first
    }

    ///Borrow committed outputs from their actual staged producer visits.
    ///Grave13 is emitted by42c200; no draw-time actor or projectile pool scan.
    fn regions(core: &MatchCore) -> ([u32; 5], [[u32; 5]; 14]) {
        let (regions, strike) = core.camera_focus_regions();
        let mut secondary = [[0; 5]; 14];
        for (index, region) in regions.iter().enumerate() {
            secondary[index] = Self::merge_region(*region, core.camera_actor_focus()[index]);
        }
        secondary[13] = core.camera_grave_focus();
        //Both Rust aliases represent the same original secondary collector.
        //An inactive alias cannot erase another committed producer's bounds.
        secondary[7] = Self::merge_region(secondary[7], *strike);
        //A live original primary keeps priority; otherwise a crate delivery
        //or Teleport landing is centred as the primary would be.
        let mut primary = core.focus_marker_words();
        if primary[0] == 0 {
            primary = core.camera_spotlight();
        }
        (primary, secondary)
    }
}
