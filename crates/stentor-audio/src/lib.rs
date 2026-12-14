//! Windows audio engine: sessions, per-app capture, boosted playback.
//!
//! Must not depend on Tauri. See `docs/ARCHITECTURE.md`.
//! Every function that talks to Windows audio needs COM on its thread: call
//! `wasapi::initialize_mta` first.

mod boost;
mod close_guard;
mod error;
mod process_tree;
mod recovery;
mod sessions;

pub use boost::{BoostStats, BoostStream, Supervision};
pub use error::AudioError;
pub use process_tree::{capture_roots, in_tree, parent_map};
pub use recovery::{Recovery, RecoveryEntry};
pub use sessions::{list_sessions, set_session_state, SessionInfo, SessionVolume, EVENT_CONTEXT};
