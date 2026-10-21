//! Physical39's embedded bouncing payload, bound by actual4334a0.
//! The shared58 carrier owns its own task lifecycle and calls this adapter.
use super::*;
use w2_sim::animal_weapons::AnimalMovementHost;
use w2_sim::hotseat_match::ProjectileContactState;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct ConfusedSheepPayloadSettings {
    pub body_mode: u32,
    pub footprint_selector: u32,
    pub ballistic: BallisticProfile,
    pub contact: ProjectileContactState,
    pub blast_power: i32,
    pub blast_variation_percent: i32,
    pub impulse_percent: i32,
    pub blast_y_offset_percent: i32,
    pub contact_blast_power: i32,
    pub contact_blast_variation_percent: i32,
    pub contact_blast_impulse_percent: i32,
    pub sprite: u32,
    pub trail: ClusterTrailProfile,
}

impl ConfusedSheepPayloadSettings {
    ///Common constructor numeric state for the actual registered39 payload.
    ///Its checked8/50/2 continuation replaces the ordinary8/0/0 template.
    pub fn initialize_body(
        self,
        packet: [u32; 11],
        friction_byte: u8,
    ) -> w2_sim::hotseat_match::BallisticBody {
        let mut body = w2_sim::hotseat_match::BallisticBody::new_with_mode(
            packet,
            self.ballistic,
            friction_byte,
            3,
        );
        body.contact = Some(self.contact);
        body
    }

    ///4334a0 on the actual shared carrier visit. The borrowed fragment host
    ///is configured for THIS checked mode3 payload and SAME registry; packet8
    ///must remain0, so it cannot select an unrelated secondary by ordinal.
    ///There are no preallocation RNG draws. Allocation failure is an ordinary
    ///constructor outcome, while a real host error rolls back the whole tick.
    pub fn emit_from_carrier<H: w2_sim::cluster_weapons::FragmentHost>(
        &self,
        parent: [u32; 11],
        position: w2_sim::ground_step::GroundPosition,
        horizontal_percent: i32,
        host: &mut H,
    ) -> Result<w2_sim::cluster_weapons::ChildConstruction, H::Error> {
        host.construct_child(w2_sim::animal_weapons::confused_sheep_packet(
            parent,
            position,
            horizontal_percent,
        ))
    }

    ///Call immediately after accepted mode3 contact continuation/414600.
    ///Exhausted counter/impact early exits never reach this callback. One
    ///percentage-variation1138 draw still occurs with variation0, followed by
    ///the synchronous contact blast before any later collision or actor visit.
    pub(in crate::hotseat_match::engine) fn after_base_contact(
        &self,
        edge: u32,
        host: &mut super::super::animal_host::NormalAnimalContext<'_, '_, '_>,
    ) -> Result<(), String> {
        if self.contact.edge_mask & 1_u32.wrapping_shl(edge) == 0 || self.contact_blast_power == 0 {
            return Ok(());
        }
        let power = host.with_random(|random| {
            Ok(random.percentage_variation(
                self.contact_blast_power,
                self.contact_blast_variation_percent,
            ))
        })?;
        host.immediate_contact_blast(host.position(), power, self.contact_blast_impulse_percent)
    }
}

///433150 copies parent descriptor68.. into task8c;4334a0 passes taska4 to
///435b40, so the payload starts at parent descriptor80, NOT Main8e5c. Its
///primary physics starts at parent8c and mode3 is parente8. The unrelated
///initializer copy toMain8e5c is not evidence of this producer's binding.
pub(in crate::hotseat_match) fn confused_sheep_payload(
    settings: &GameWeaponSettings,
    id: GameWeaponId,
) -> Result<ConfusedSheepPayloadSettings, String> {
    if id.value() != 39 || settings.discriminators(id) != [3, 0, 508] {
        return Err("The Confused Sheep payload requires its checked physical39 carrier.".into());
    }
    Ok(ConfusedSheepPayloadSettings {
        body_mode: 3,
        footprint_selector: 3,
        ballistic: BallisticProfile {
            force_velocity_percent: 100,
            force_wind_percent: 0,
            force_random_percent: 0,
            force_gravity_percent: 100,
            bounce_percent: 50,
            friction_percent: 30,
            collision_mask: 0x441e00,
            impact_detonation_mask: 0,
            primary_fuse_ms: 9000,
            secondary_fuse_ms: 0,
            late_fuse_notice: false,
        },
        contact: ProjectileContactState {
            edge_mask: 8,
            reverse_percent: 50,
            remaining: 2,
        },
        blast_power: 50,
        blast_variation_percent: 0,
        impulse_percent: 100,
        blast_y_offset_percent: 0,
        contact_blast_power: 50,
        contact_blast_variation_percent: 0,
        contact_blast_impulse_percent: 100,
        sprite: 509,
        trail: ClusterTrailProfile {
            dry_rate: 0,
            wet_rate: 50,
        },
    })
}
