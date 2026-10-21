/// Immutable checked scheme choices. The existing preparation resolves default
/// terrain friction before constructing OptionProjection; no terrain-dependent
/// default is guessed here. Common factory keeps its existing gravity formula.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::hotseat_match) struct EnvironmentOptions {
    pub round_seconds: u16,
    pub water_rise_pixels: u8,
    pub reduce_energy: bool,
    pub turn_off_user_select: bool,
    pub wind_strength: u8,
    pub friction_byte: u8,
    pub hide_time: bool,
}
impl EnvironmentOptions {
    pub fn from_checked(configuration: &crate::hotseat_match::CheckedHotseatSetup) -> Self {
        Self {
            round_seconds: configuration.round_seconds,
            water_rise_pixels: configuration.water_rise_pixels,
            reduce_energy: configuration.reduce_energy,
            turn_off_user_select: configuration.turn_off_user_select,
            wind_strength: configuration.wind_percent,
            friction_byte: configuration.friction_byte,
            hide_time: configuration.hide_time,
        }
    }
}
