//! Pure mixer logic: gain, limiter, ducking, settings.
//!
//! Nothing here may depend on Windows audio, Tauri or any other UI, so the
//! same code serves the web version and the later Slint version.

mod gain;
mod gain_ramp;
mod leak_guard;
mod limiter;
mod play_queue;

pub use gain::{plan_volume, VolumePlan, BOOST_SESSION_VOLUME, MAX_VOLUME};
pub use gain_ramp::GainRamp;
pub use leak_guard::LeakGuard;
pub use limiter::Limiter;
pub use play_queue::{DelayWatch, PlayQueue};
