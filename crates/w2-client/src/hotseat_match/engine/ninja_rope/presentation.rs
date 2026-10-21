//! Readonly host line geometry from the committed rope and constraint cells.
//! This uses the proved physical segment directions; line colour/thickness are
//! desktop presentation choices, not an original rasterisation comparison.
use super::RopeState;
use w2_sim::worm_movement::PreparedControl;
use w2_sim::{
    ground_step::GroundPosition,
    mobility_tools::constraint::{ConstraintState, constraint_coefficients},
    ninja_rope::RopeWords,
};

pub(in crate::hotseat_match) struct RopeLine {
    points: [GroundPosition; 258],
    used: usize,
}
impl RopeLine {
    pub fn points(&self) -> &[GroundPosition] {
        &self.points[..self.used]
    }
}

pub(in crate::hotseat_match) fn rope_line(
    actor: &PreparedControl,
    state: &RopeState,
) -> Result<Option<RopeLine>, String> {
    let entry = actor.words().body.contact.landing.entry;
    //4149c0 uses the common104 guard for Rope and Bungee. The minimal
    //visuals path keeps this essential tether cue when theme layers are off.
    line(
        actor.words().body.contact.landing.position,
        entry.word_104 != 0,
        entry.word_130 != 0,
        actor.constraint(),
        state.snapshot(actor),
    )
}

fn line(
    position: GroundPosition,
    attached: bool,
    allocated: bool,
    constraint: &ConstraintState,
    rope: RopeWords,
) -> Result<Option<RopeLine>, String> {
    let mut result = RopeLine {
        points: [GroundPosition { x: 0, y: 0 }; 258],
        used: 0,
    };
    if attached {
        if !allocated || !(1..=256).contains(&constraint.count_114) {
            return Err("The committed rope has no bounded active segment storage.".into());
        }
        let mut point = constraint.anchor_108;
        result.points[0] = point;
        result.used = 1;
        let mut phase = 0_i32;
        //Each preceding segment is eight pixels. The last partial segment
        //ends at the ACTUAL committed body, not a reconstructed body position.
        for segment in &constraint.segments_130[..constraint.count_114 as usize - 1] {
            phase = phase.wrapping_add(segment.angle_delta_4);
            let coefficients = constraint_coefficients(phase);
            point.x = point.x.wrapping_add(coefficients.sine.wrapping_mul(8));
            point.y = point.y.wrapping_sub(coefficients.cosine.wrapping_mul(8));
            result.points[result.used] = point;
            result.used += 1;
        }
        result.points[result.used] = position;
        result.used += 1;
    } else if rope.word_22c != 0 {
        let direction = w2_sim::hotseat_match::phase_vector(rope.word_238 as u16);
        result.points[0] = position;
        result.points[1] = GroundPosition {
            x: position
                .x
                .wrapping_add(direction.x.wrapping_mul(rope.word_230)),
            y: position
                .y
                .wrapping_sub(direction.y.wrapping_mul(rope.word_230)),
        };
        result.used = 2;
    } else {
        return Ok(None);
    }
    Ok(Some(result))
}
