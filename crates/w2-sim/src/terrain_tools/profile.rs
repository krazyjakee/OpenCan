use super::TerrainToolId;
use crate::hotseat_match::phase_vector;

///Exact421170/422740 operands: descriptor6c damage,70 strength,74 angle;
///78 initializes the signed actor250 lifetime counter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DigProfile {
    pub damage: i32,
    pub strength: i32,
    pub angle_degrees: i32,
    pub duration_ms: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainToolProfile {
    BlowTorch(DigProfile),
    PneumaticDrill(DigProfile),
    Girder,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainToolProfileError {
    FactoryKind,
    ByteSetting,
    Duration,
    Aim,
    Facing,
}

impl TerrainToolProfile {
    pub const fn initialized(id: TerrainToolId) -> Self {
        let dig = DigProfile {
            damage: 15,
            strength: 30,
            angle_degrees: 45,
            duration_ms: 5000,
        };
        match id {
            TerrainToolId::BlowTorch => Self::BlowTorch(dig),
            TerrainToolId::PneumaticDrill => Self::PneumaticDrill(dig),
            TerrainToolId::Girder => Self::Girder,
        }
    }

    pub const fn id(self) -> TerrainToolId {
        match self {
            Self::BlowTorch(_) => TerrainToolId::BlowTorch,
            Self::PneumaticDrill(_) => TerrainToolId::PneumaticDrill,
            Self::Girder => TerrainToolId::Girder,
        }
    }

    pub fn checked(self, factory_kind: [u32; 2]) -> Result<Self, TerrainToolProfileError> {
        if factory_kind != self.id().factory_kind() {
            return Err(TerrainToolProfileError::FactoryKind);
        }
        if let Self::BlowTorch(dig) | Self::PneumaticDrill(dig) = self {
            if [dig.damage, dig.strength, dig.angle_degrees]
                .into_iter()
                .any(|value| !(0..=255).contains(&value))
            {
                return Err(TerrainToolProfileError::ByteSetting);
            }
            if !(0..=65535).contains(&dig.duration_ms) {
                return Err(TerrainToolProfileError::Duration);
            }
        }
        Ok(self)
    }

    ///424090 kind4: only Blow Torch obtains sine/cosine. Neither branch draws
    ///trigger spread RNG. The common launch record retains target words.
    pub fn packet_direction(
        self,
        aim: i32,
        facing: i32,
    ) -> Result<[i32; 2], TerrainToolProfileError> {
        if facing != -1 && facing != 1 {
            return Err(TerrainToolProfileError::Facing);
        }
        if !(0..=0x10000).contains(&aim) {
            return Err(TerrainToolProfileError::Aim);
        }
        if matches!(self, Self::BlowTorch(_)) {
            let angle = if facing < 0 { 0x20000 - aim } else { aim };
            let direction = phase_vector((angle / 2) as u16);
            Ok([direction.x, direction.y.wrapping_neg()])
        } else {
            Ok([0, 0])
        }
    }
}
