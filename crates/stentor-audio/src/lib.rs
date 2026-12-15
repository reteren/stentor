//! Windows audio engine: sessions, per-app capture, boosted playback.
//!
//! Must not depend on Tauri. See `docs/ARCHITECTURE.md`.
//! Every function that talks to Windows audio needs COM on its thread: call
//! `wasapi::initialize_mta` first.

mod boost;
mod close_guard;
mod error;
mod guard;
mod master;
mod mixer;
mod process_tree;
mod program_info;
mod recovery;
mod sessions;

pub use boost::{BoostStats, BoostStream, Supervision};
pub use error::AudioError;
pub use guard::{restore_after_exit, stop_mixers};
pub use master::{master_state, set_master, MasterState};
pub use mixer::{DeviceState, MeterState, Mixer, MixerEvent, MixerState, ProgramState};
pub use process_tree::{capture_roots, in_tree, parent_map};
pub use program_info::{program_icon, program_name, ICON_SIZE};
pub use recovery::{Recovery, RecoveryEntry};
pub use sessions::{list_sessions, set_session_state, SessionInfo, SessionVolume, EVENT_CONTEXT};
