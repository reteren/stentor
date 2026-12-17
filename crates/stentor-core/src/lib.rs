//! Pure mixer logic: gain, limiter, ducking, settings.
//!
//! Nothing here may depend on Windows audio, Tauri or any other UI, so the
//! same code serves the web version and the later Slint version.

mod channel;
mod color;
mod ducking;
mod effects;
mod fader;
mod gain;
mod gain_ramp;
mod history;
mod hotkey;
mod hsv;
mod json_file;
mod leak_guard;
mod lift;
mod limiter;
mod meter;
mod order;
mod play_queue;
mod scroll_bar;
mod settings;
mod skin;
mod soft_clip;
mod theme;
mod update;
mod volume_switch;
pub mod zoom;

pub use channel::{Channel, Step};
pub use color::Color;
pub use ducking::{Ducker, Ducking, Role, VoiceTuning};
pub use effects::{Band, EffectChain, Effects, BANDS};
pub use fader::{fader_drag, fader_step, Wheel, FADER_MAX};
pub use gain::{plan_volume, VolumePlan, BOOST_SESSION_VOLUME, MAX_VOLUME};
pub use gain_ramp::GainRamp;
pub use history::{Change, History, MERGE_WITHIN};
pub use hotkey::{hotkey, KeyPress};
pub use hsv::{parse_hex, Hsv};
pub use json_file::{load_json, save_json};
pub use leak_guard::LeakGuard;
pub use lift::QuietLift;
pub use limiter::Limiter;
pub use meter::{meter_position, Ballistics, MeterReading};
pub use order::playing_first;
pub use play_queue::{DelayWatch, PlayQueue};
pub use scroll_bar::{BarPress, ScrollBar};
pub use settings::Settings;
pub use skin::{Skin, MAIN_COLOR};
pub use soft_clip::SoftClip;
pub use theme::{Palette, Theme, ThemeColor, ThemeColors, Themes};
pub use update::{newer_release, parse_version, Release, RELEASES};
pub use volume_switch::{Phase, VolumeSwitch};
