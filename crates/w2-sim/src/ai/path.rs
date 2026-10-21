use super::NavigationCandidate;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CpuPathState {
    Following,
    ContinuePhase,
    Restart,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuPathVisit {
    pub state: CpuPathState,
    pub action: Option<i32>,
    ///The original virtualFC alignment is an explicit position intent. Its
    ///normal consumer must commit it through the same checked world transaction;
    ///a prediction or test must never write a live actor directly.
    pub alignment: Option<[i32; 2]>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CpuPathError<E> {
    MissingRecord(usize),
    World(E),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CpuPathFollower {
    pub next_offset: usize,
    pub action: i8,
    pub previous: [i16; 2],
    pub target: [i16; 2],
    pub started: bool,
    pub stalled: u32,
    pub recoveries: u32,
}

impl CpuPathFollower {
    pub const fn new(candidate: NavigationCandidate, recoveries: u32) -> Self {
        Self {
            next_offset: candidate.path_offset,
            action: 0,
            previous: [0; 2],
            target: candidate.position,
            started: false,
            stalled: 0,
            recoveries,
        }
    }

    ///457560 then457360 then457560, in the actual parent dispatch order.
    ///Malformed path data/world-service errors retain the complete follower.
    pub fn visit<E>(
        &mut self,
        mode: u32,
        position: [i32; 2],
        paths: &[u8],
        mut can_occupy: impl FnMut([i32; 2]) -> Result<bool, E>,
    ) -> Result<CpuPathVisit, CpuPathError<E>> {
        let mut staged = *self;
        let result = staged.visit_inner(mode, position, paths, &mut can_occupy)?;
        *self = staged;
        Ok(result)
    }

    fn visit_inner<E>(
        &mut self,
        mode: u32,
        mut position: [i32; 2],
        paths: &[u8],
        can_occupy: &mut impl FnMut([i32; 2]) -> Result<bool, E>,
    ) -> Result<CpuPathVisit, CpuPathError<E>> {
        let mut out = CpuPathVisit {
            state: CpuPathState::Following,
            action: None,
            alignment: None,
        };
        if !(0x65..=0x67).contains(&mode) {
            return Ok(out);
        }
        self.progress(mode, position, &mut out);
        if self.action != 0 || out.state == CpuPathState::Restart {
            return Ok(out);
        }
        self.stalled = 0;
        let (previous, action) = record(paths, self.next_offset)?;
        self.action = action;
        if action == 0 {
            let alignment = self.target.map(|word| i32::from(word) << 16);
            if can_occupy(alignment).map_err(CpuPathError::World)? {
                out.alignment = Some(alignment);
                out.state = CpuPathState::ContinuePhase;
                self.recoveries = 0;
            } else {
                self.restart(&mut out);
            }
            return Ok(out);
        }
        self.previous = previous;
        self.next_offset += 5;
        self.target = record(paths, self.next_offset)?.0;
        if action == 4 {
            let alignment = previous.map(|word| i32::from(word) << 16);
            if !can_occupy(alignment).map_err(CpuPathError::World)? {
                self.action = 0;
                self.restart(&mut out);
                return Ok(out);
            }
            position = alignment;
            out.alignment = Some(alignment);
        }
        self.started = false;
        self.progress(mode, position, &mut out);
        Ok(out)
    }

    fn restart(&mut self, out: &mut CpuPathVisit) {
        self.recoveries = self.recoveries.wrapping_add(1);
        out.state = CpuPathState::Restart;
    }

    fn progress(&mut self, mode: u32, position: [i32; 2], out: &mut CpuPathVisit) {
        let target = self.target.map(i32::from);
        let distance = (position[0] >> 16)
            .wrapping_sub(target[0])
            .wrapping_abs()
            .wrapping_add((position[1] >> 16).wrapping_sub(target[1]).wrapping_abs());
        match self.action {
            -3 | -2 | 2 | 3 => {
                if !self.started {
                    self.started = true;
                    out.action = Some(i32::from(self.action));
                } else if distance <= 5 {
                    self.action = 0;
                } else {
                    self.restart(out);
                }
            }
            -1 | 1 => {
                if distance > 32 {
                    self.restart(out);
                } else if distance <= 5
                    && ((self.action < 0
                        && position[0] <= target[0].wrapping_add(3).wrapping_shl(16))
                        || (self.action > 0
                            && position[0] >= target[0].wrapping_sub(3).wrapping_shl(16)))
                {
                    self.action = 0;
                } else {
                    out.action = Some(i32::from(self.action));
                }
                if mode != 0x66 {
                    self.stalled = self.stalled.wrapping_add(1);
                    if self.stalled > 50 {
                        self.restart(out);
                    }
                }
            }
            4 => {
                if distance > 5 {
                    self.stalled = self.stalled.wrapping_add(1);
                    if self.stalled > 50 {
                        self.restart(out);
                        return;
                    }
                }
                self.action = 0;
            }
            _ => {}
        }
    }
}

fn record<E>(paths: &[u8], offset: usize) -> Result<([i16; 2], i8), CpuPathError<E>> {
    let Some(end) = offset.checked_add(5) else {
        return Err(CpuPathError::MissingRecord(offset));
    };
    let Some(bytes) = paths.get(offset..end) else {
        return Err(CpuPathError::MissingRecord(offset));
    };
    Ok((
        [
            i16::from_le_bytes([bytes[0], bytes[1]]),
            i16::from_le_bytes([bytes[2], bytes[3]]),
        ],
        bytes[4] as i8,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jump_is_emitted_once_then_waits_for_real_idle_before_its_landing_check() {
        let mut follower = CpuPathFollower::new(
            NavigationCandidate {
                position: [8, 30],
                path_offset: 0,
            },
            0,
        );
        let path = [8, 0, 30, 0, 2, 24, 0, 30, 0, 0];
        let start = [8 << 16, 30 << 16];
        let first = follower
            .visit(0x67, start, &path, |_| Ok::<_, ()>(true))
            .unwrap();
        assert_eq!(first.action, Some(2));
        let airborne = follower;
        assert_eq!(
            follower
                .visit(0x6e, start, &path, |_| Ok::<_, ()>(true))
                .unwrap()
                .action,
            None
        );
        assert_eq!(follower, airborne);
        let landed = [24 << 16, 30 << 16];
        let final_visit = follower
            .visit(0x65, landed, &path, |_| Ok::<_, ()>(true))
            .unwrap();
        assert_eq!(final_visit.state, CpuPathState::ContinuePhase);
        assert_eq!(final_visit.alignment, Some(landed));
    }

    #[test]
    fn bad_path_or_failed_world_read_does_not_advance_the_retained_owner() {
        let mut follower = CpuPathFollower::new(
            NavigationCandidate {
                position: [8, 30],
                path_offset: 0,
            },
            2,
        );
        let initial = follower;
        assert_eq!(
            follower.visit(0x67, [8 << 16, 30 << 16], &[], |_| Ok::<_, ()>(true)),
            Err(CpuPathError::MissingRecord(0))
        );
        assert_eq!(follower, initial);
        let path = [8, 0, 30, 0, 0];
        assert_eq!(
            follower.visit(0x67, [8 << 16, 30 << 16], &path, |_| Err("fixture failure")),
            Err(CpuPathError::World("fixture failure"))
        );
        assert_eq!(follower, initial);
    }
}
