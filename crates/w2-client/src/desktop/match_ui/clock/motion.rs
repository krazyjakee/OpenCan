//!43aa40 moves4e0 toward4e4 by0xccc on ordinary work only. The
//!existing committed work receipt supplies the surrounding target writers;
//!painting, base events, pause and wall time cannot advance this interpolation.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ClockMotion {
    visibility: i32,
    target: i32,
}

impl ClockMotion {
    pub(crate) fn visibility(self) -> i32 {
        self.visibility
    }

    pub(crate) fn work_visit(&mut self, hide_before: bool, hide_after: bool, show_after: bool) {
        if hide_before {
            self.target = 0;
        }
        let difference = self.target.wrapping_sub(self.visibility);
        if difference.abs() < 0xccc {
            self.visibility = self.target;
        } else if difference < 0 {
            self.visibility = self.visibility.wrapping_sub(0xccc);
        } else {
            self.visibility = self.visibility.wrapping_add(0xccc);
        }
        //439210/438fd0 run later in this SAME controller visit. In particular
        //a new owner does not get an extra interpolation step on activation.
        if hide_after {
            self.target = 0;
        }
        if show_after {
            self.target = 65536;
        }
    }
}
