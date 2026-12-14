//! Pure mixer logic: gain, limiter, ducking, settings.
//!
//! Nothing here may depend on Windows audio, Tauri or any other UI, so the
//! same code serves the web version and the later Slint version.

mod gain;
mod leak_guard;
mod limiter;

pub use gain::{plan_volume, VolumePlan, BOOST_SESSION_VOLUME, MAX_VOLUME};
pub use leak_guard::LeakGuard;
pub use limiter::Limiter;
