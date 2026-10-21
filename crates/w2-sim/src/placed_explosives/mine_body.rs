use super::MineProfile;
use crate::{
    ground_step::GroundPosition,
    hotseat_match::{BallisticBody, BallisticProfile},
};

///451cb0 physical constructor output for the common registry's one body.
///Response88 is an actual common contact-policy field, not a second physics
///state. This constructor projection agrees with MineState::response_88;
///the normal entry retains that one authoritative family word, not a copy in
///another physics owner. normal_mine_physics selects the shared position response.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MineBodyInit {
    pub body: BallisticBody,
    pub response_88: u32,
    pub category_78: u8,
    pub word_9c: i32,
}

///The caller has just run the SAME44ff30 registry query with initial mask40000
///against packet origin; zero means accepted. The original doesn't invent a
///spawn failure for a blocked origin: it retains base4138d0 CC=0,D0=fc000000.
///This constructor doesn't perform separate world ground-seeking;427070 owns
///that explicitly distinct producer. Ordinary deployment supplies seek=0.
pub fn mine_body(
    profile: MineProfile,
    packet: [u32; 11],
    friction: u8,
    origin_clear: bool,
) -> MineBodyInit {
    let physical = BallisticProfile {
        force_velocity_percent: 100,
        force_wind_percent: 0,
        force_random_percent: 0,
        force_gravity_percent: 100,
        bounce_percent: 0,
        friction_percent: 0,
        collision_mask: 0xe44200,
        impact_detonation_mask: 0,
        primary_fuse_ms: 0,
        secondary_fuse_ms: 0,
        late_fuse_notice: false,
    };
    //Use the sole common force/sweep/contact/water owner. Mine has no435b40
    //mode3 additional contact handler and no shared437cc0 fuse/late notice.
    let mut body = BallisticBody::new_with_mode(packet, physical, friction, 2);
    if !origin_clear {
        body.position = GroundPosition::new(0, 0xfc00_0000_u32 as i32);
    }
    body.primary_fuse_ms = 0;
    body.secondary_fuse_ms = 0;
    body.motion.contact_b4 = 0x9999;
    body.motion.contact_b8 = 0x9999;
    body.motion.contact_bc = if profile.arming_ms == 0 {
        (i32::from(friction) << 16) / 100
    } else {
        0
    };
    let sum = (packet[2] as i32).wrapping_add(packet[3] as i32);
    let word_9c = (((sum / 256) as u32 & 0xffff) / 20).wrapping_add(0xcccc) as i32;
    MineBodyInit {
        body,
        response_88: u32::from(profile.arming_ms == 0),
        category_78: 13,
        word_9c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile(arming_ms: i32) -> MineProfile {
        MineProfile {
            trigger_radius: 48,
            arming_ms,
            proximity_mask: 0x1e00,
            fuse_ms: 3000,
            retained_y_bias: 20,
            retained_impulse: 100,
            blast_power: 50,
            retained_variation: 0,
        }
    }
    #[test]
    fn actual_mine_body_is_not_a_mode3_projectile_or_its_packet_fuse() {
        let packet = [
            2,
            3,
            4 << 16,
            5 << 16,
            123,
            (-456_i32) as u32,
            9,
            10,
            18,
            255,
            999000,
        ];
        for arming in [i32::MIN, -1, 0, 1, 255000] {
            for friction in [0, 1, 96, 100, 255] {
                let init = mine_body(profile(arming), packet, friction, true);
                assert_eq!(
                    (init.category_78, init.body.collision_mask, init.response_88),
                    (13, 0xe44200, u32::from(arming == 0))
                );
                assert_eq!(
                    (init.body.primary_fuse_ms, init.body.secondary_fuse_ms),
                    (0, 0)
                );
                assert_eq!(
                    init.body.velocity,
                    crate::motion_step::MotionVelocity { x: 123, y: -456 }
                );
                assert_eq!(
                    (init.body.motion.contact_b4, init.body.motion.contact_b8),
                    (0x9999, 0x9999)
                );
                assert_eq!(
                    init.body.motion.contact_bc,
                    if arming == 0 {
                        (i32::from(friction) << 16) / 100
                    } else {
                        0
                    }
                );
                assert!(init.body.contact.is_none());
                assert!(!init.body.notice_pending());
            }
        }
    }
    #[test]
    fn rejected_initial_position_retains_base_off_world_origin_without_dropping_velocity() {
        let packet = [0, 0, 12345, 67890, 100, 200, 0, 0, 18, 0, 0];
        let rejected = mine_body(profile(1), packet, 96, false);
        assert_eq!(rejected.body.position, GroundPosition::new(0, -0x4000000));
        assert_eq!(
            rejected.body.velocity,
            crate::motion_step::MotionVelocity { x: 100, y: 200 }
        );
        let accepted = mine_body(profile(1), packet, 96, true);
        assert_eq!(
            accepted.body.position,
            GroundPosition { x: 12345, y: 67890 }
        );
        assert_eq!(accepted.word_9c, rejected.word_9c);
    }
    #[test]
    fn constructor_seed_uses_wrapped_signed_sum_and_truncation_before_low_word() {
        for (x, y) in [
            (i32::MAX, 1),
            (i32::MIN, -1),
            (-257, 0),
            (-255, 0),
            (-1, 0),
            (0, 0),
            (256, 0),
        ] {
            let mut packet = [0; 11];
            packet[2] = x as u32;
            packet[3] = y as u32;
            let init = mine_body(profile(0), packet, 96, true);
            let shifted = x.wrapping_add(y) / 256;
            assert_eq!(init.word_9c, ((shifted as u32 & 65535) / 20 + 52428) as i32);
        }
    }
}
