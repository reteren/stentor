//! The master volume of an output device: the slider Windows shows for the device itself.
//! Changing it changes no program's own volume, so nothing goes into the recovery file.

use serde::Serialize;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::System::Com::CLSCTX_ALL;

use crate::error::AudioError;
use crate::sessions::open_device;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MasterState {
    /// 0..=1, as in the Windows volume slider.
    pub volume: f32,
    pub muted: bool,
    /// Loudest sample since the last reading, 0..=1.
    pub peak: f32,
}

/// `device` is an endpoint id; `None` is the Windows default output.
/// Sets up COM on the calling thread itself.
pub fn master_state(device: Option<&str>) -> Result<MasterState, AudioError> {
    wasapi::initialize_mta().ok().map_err(AudioError::from)?;
    let device = open_device(device)?;
    // SAFETY: plain COM calls on interfaces this function owns.
    unsafe {
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let meter: IAudioMeterInformation = device.Activate(CLSCTX_ALL, None)?;
        Ok(MasterState {
            volume: volume.GetMasterVolumeLevelScalar()?,
            muted: volume.GetMute()?.as_bool(),
            peak: meter.GetPeakValue()?,
        })
    }
}

pub fn set_master(device: Option<&str>, volume: f32, muted: bool) -> Result<(), AudioError> {
    wasapi::initialize_mta().ok().map_err(AudioError::from)?;
    let device = open_device(device)?;
    // SAFETY: plain COM calls; a null event context is allowed.
    unsafe {
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        endpoint.SetMasterVolumeLevelScalar(volume.clamp(0.0, 1.0), std::ptr::null())?;
        endpoint.SetMute(muted, std::ptr::null())?;
    }
    Ok(())
}
