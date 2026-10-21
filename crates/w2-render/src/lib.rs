//! Checked presentation primitives independent of host APIs and gameplay state.
//!
//! Indexed drawing preserves a supported original byte-copy profile, and line
//! rasterisation reproduces the original outlined-line and span pixel sets.
//! Palette display, GPU/window ownership and animation clocks remain separate
//! consumers.

#![no_std]

pub mod indexed;
pub mod line;
pub mod placement;
