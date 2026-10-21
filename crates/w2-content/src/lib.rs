//! Pure frontend content utilities recovered from the original game.
//!
//! The frontend random stream does not establish gameplay or terrain-generator
//! random behavior. Every stream requires an explicit seed from its caller.

#![no_std]

pub mod frontend_random;
pub mod frontend_waveform;
pub mod generation_random;

pub use frontend_random::{FrontendRandom, MAX_SHUFFLE_BYTES, ShuffleError};

pub mod terrain_code;
pub use terrain_code::{
    CanonicalCodeError, CanonicalTerrainCode, TerrainCodeError, TextCodeError,
    format_canonical_terrain_code, parse_canonical_terrain_code, parse_numeric_terrain_code,
    parse_text_terrain_code, parse_text_terrain_code_with_random,
};

pub mod roster_shuffle;

pub mod logic_seed;
