use std::path::PathBuf;

use windows::core::{Interface, GUID, HSTRING, PWSTR};
use windows::Win32::Foundation::{MAX_PATH, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, AudioSessionStateActive, AudioSessionStateExpired, IAudioSessionControl2,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::process_tree::OwnedHandle;
use crate::AudioError;

/// Marks volume changes made by Stentor in session notifications.
pub const EVENT_CONTEXT: GUID = GUID::from_u128(0x5c3e9f0a_7d41_4b86_9a2e_51d07b6ec1f4);

/// One program's audio session on one output device.
#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub pid: u32,
    pub exe: PathBuf,
    pub device_id: String,
    pub instance_id: String,
    pub volume: f32,
    pub muted: bool,
    /// Whether the session is playing right now.
    pub active: bool,
}

/// Sessions of one output device; `None` is the system default.
///
/// Skips system sounds, Stentor itself and programs that cannot be inspected.
pub fn list_sessions(device_id: Option<&str>) -> Result<Vec<SessionInfo>, AudioError> {
    let device = open_device(device_id)?;
    // SAFETY: the returned string is copied and freed once.
    let device_id = unsafe { take_string(device.GetId()?) };
    let mut sessions = Vec::new();
    for control in controls(&device)? {
        // A session that vanished or is off limits must not hide the others.
        if let Ok(Some(session)) = describe(&control, &device_id) {
            sessions.push(session);
        }
    }
    Ok(sessions)
}

/// Volume control of one session. Keeps the Windows session object alive, so
/// it still works after the program has exited.
pub struct SessionVolume(ISimpleAudioVolume);

impl SessionVolume {
    /// Finds the session with this instance identifier.
    pub fn open(device_id: &str, instance_id: &str) -> Result<Self, AudioError> {
        for control in controls(&open_device(Some(device_id))?)? {
            // SAFETY: plain COM calls; the returned string is copied and freed once.
            unsafe {
                let Ok(id) = control.GetSessionInstanceIdentifier() else { continue };
                if take_string(id) == instance_id {
                    return Ok(Self(control.cast()?));
                }
            }
        }
        Err(AudioError::SessionNotFound(instance_id.to_owned()))
    }

    /// Current volume and mute.
    pub fn get(&self) -> Result<(f32, bool), AudioError> {
        // SAFETY: plain COM calls.
        unsafe { Ok((self.0.GetMasterVolume()?, self.0.GetMute()?.as_bool())) }
    }

    /// Loudest sample of the last few milliseconds.
    pub fn peak(&self) -> Result<f32, AudioError> {
        // SAFETY: plain COM calls.
        unsafe { Ok(self.0.cast::<IAudioMeterInformation>()?.GetPeakValue()?) }
    }

    pub fn set(&self, volume: f32, muted: bool) -> Result<(), AudioError> {
        self.set_volume(volume)?;
        self.set_muted(muted)
    }

    pub fn set_muted(&self, muted: bool) -> Result<(), AudioError> {
        // SAFETY: plain COM call; the event context outlives it.
        unsafe { self.0.SetMute(muted, &EVENT_CONTEXT)? };
        Ok(())
    }

    /// Leaves mute as it is.
    pub fn set_volume(&self, volume: f32) -> Result<(), AudioError> {
        // SAFETY: plain COM call; the event context outlives it.
        unsafe { self.0.SetMasterVolume(volume, &EVENT_CONTEXT)? };
        Ok(())
    }
}

/// Sets volume and mute of the session with this instance identifier.
pub fn set_session_state(
    device_id: &str,
    instance_id: &str,
    volume: f32,
    muted: bool,
) -> Result<(), AudioError> {
    SessionVolume::open(device_id, instance_id)?.set(volume, muted)
}

pub(crate) fn open_device(device_id: Option<&str>) -> Result<IMMDevice, AudioError> {
    // SAFETY: plain COM calls; the id string outlives them.
    unsafe {
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        Ok(match device_id {
            Some(id) => enumerator.GetDevice(&HSTRING::from(id))?,
            None => enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia)?,
        })
    }
}

fn controls(device: &IMMDevice) -> Result<Vec<IAudioSessionControl2>, AudioError> {
    // SAFETY: plain COM calls.
    unsafe {
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let list = manager.GetSessionEnumerator()?;
        let count = list.GetCount()?;
        Ok((0..count).filter_map(|i| list.GetSession(i).ok()?.cast().ok()).collect())
    }
}

fn describe(control: &IAudioSessionControl2, device_id: &str) -> Result<Option<SessionInfo>, AudioError> {
    // SAFETY: plain COM calls; the returned string is copied and freed once.
    unsafe {
        let state = control.GetState()?;
        if state == AudioSessionStateExpired || control.IsSystemSoundsSession() == S_OK {
            return Ok(None);
        }
        let pid = control.GetProcessId()?;
        if pid == 0 || pid == std::process::id() {
            return Ok(None);
        }
        let simple: ISimpleAudioVolume = control.cast()?;
        Ok(Some(SessionInfo {
            pid,
            exe: exe_path(pid)?,
            device_id: device_id.to_owned(),
            instance_id: take_string(control.GetSessionInstanceIdentifier()?),
            volume: simple.GetMasterVolume()?,
            muted: simple.GetMute()?.as_bool(),
            active: state == AudioSessionStateActive,
        }))
    }
}

pub(crate) fn exe_path(pid: u32) -> Result<PathBuf, AudioError> {
    let mut buffer = vec![0u16; MAX_PATH as usize * 4];
    let mut len = buffer.len() as u32;
    // SAFETY: the handle is valid until dropped; `len` is the buffer size.
    unsafe {
        let process = OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid)?);
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut len)?;
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len as usize])))
}

/// Copies a string allocated by COM and frees the original.
///
/// # Safety
/// `text` must be a valid, null-terminated string from the COM task allocator.
unsafe fn take_string(text: PWSTR) -> String {
    let copy = String::from_utf16_lossy(text.as_wide());
    CoTaskMemFree(Some(text.0.cast()));
    copy
}
