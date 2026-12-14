//! Plays an inaudible 19 kHz tone until it is closed. A program to boost when
//! the whole app is checked by hand, for example in Windows Sandbox.
//!
//! Run: `cargo run --release -p stentor-audio --example tone_player`

mod common;

fn main() -> common::Res {
    wasapi::initialize_mta().ok()?;
    common::play_tone(0.004)
}
