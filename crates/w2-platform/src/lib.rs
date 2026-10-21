//! Host presentation capabilities, independent of simulation and asset paths.
//! Optional audio owns output devices/decoding; the caller supplies owned readers.

pub mod audio;
pub mod audio_settings;
pub mod audio_store;
pub mod controller;
pub mod gain_plan;
pub mod original_audio;
pub mod sound_plan;
#[cfg(test)]
mod test_audio;
pub mod voice_gain;
pub mod voice_plan;
