//! Reads, never changes, the master volume of every active output device and
//! whether the device applies it in hardware.
//!
//! Run: `cargo run --release -p stentor-audio --example endpoint_probe`

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eRender, IMMDeviceEnumerator, MMDeviceEnumerator, DEVICE_STATE_ACTIVE};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED};

fn main() -> windows::core::Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let devices = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        for i in 0..devices.GetCount()? {
            let device = devices.Item(i)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let scalar = volume.GetMasterVolumeLevelScalar()?;
            let db = volume.GetMasterVolumeLevel()?;
            let hardware = volume.QueryHardwareSupport()?;
            let (mut min, mut max, mut step) = (0.0, 0.0, 0.0);
            volume.GetVolumeRange(&mut min, &mut max, &mut step)?;
            println!(
                "device {i}: slider {:.0} %, {db:.1} dB, range {min:.1}..{max:.1} dB, hardware volume {}",
                scalar * 100.0,
                hardware & 1 != 0
            );
        }
    }
    Ok(())
}
