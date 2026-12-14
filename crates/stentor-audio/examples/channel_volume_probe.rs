//! Compares two ways to attenuate another program: the session volume and the
//! per-channel session volume. Checks whether the channel volume is applied
//! before process loopback capture and whether Windows remembers it.
//!
//! The probe starts itself as a child that plays a very quiet 440 Hz tone.
//! Results are in `docs/RESEARCH.md`.
//!
//! Run: `cargo run -p stentor-audio --example channel_volume_probe`

use std::collections::VecDeque;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};

use wasapi::{initialize_mta, AudioClient, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows::core::Interface;
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IChannelAudioVolume, ISimpleAudioVolume,
};
use windows::Win32::System::Com::CLSCTX_ALL;

type Res<T = ()> = Result<T, Box<dyn std::error::Error>>;

const TONE_PEAK: f32 = 0.01;

fn format() -> WaveFormat {
    WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None)
}

fn play() -> Res {
    let mut client = DeviceEnumerator::new()?.get_default_device(Direction::Render)?.get_iaudioclient()?;
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 200_000 };
    client.initialize_client(&format(), Direction::Render, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    client.start_stream()?;
    let mut n = 0u32;
    loop {
        let mut bytes = Vec::new();
        for _ in 0..client.get_available_space_in_frames()? {
            let sample = (n as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * TONE_PEAK;
            n = (n + 1) % 48_000;
            bytes.extend_from_slice(&sample.to_le_bytes());
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        render.write_to_device(&bytes, None)?;
        event.wait_for_event(1000)?;
    }
}

struct Player {
    child: Child,
    simple: ISimpleAudioVolume,
    channels: IChannelAudioVolume,
}

impl Player {
    fn start() -> Res<Self> {
        let child = Command::new(std::env::current_exe()?).arg("play").spawn()?;
        for _ in 0..50 {
            sleep(Duration::from_millis(100));
            let device = DeviceEnumerator::new()?.get_default_device(Direction::Render)?;
            // SAFETY: plain COM calls.
            unsafe {
                let manager: IAudioSessionManager2 = device.as_immdevice().Activate(CLSCTX_ALL, None)?;
                let list = manager.GetSessionEnumerator()?;
                for i in 0..list.GetCount()? {
                    let control: IAudioSessionControl2 = list.GetSession(i)?.cast()?;
                    if control.GetProcessId()? == child.id() {
                        return Ok(Self { child, simple: control.cast()?, channels: control.cast()? });
                    }
                }
            }
        }
        Err("the child has no audio session".into())
    }

    fn set_channels(&self, volume: f32) -> Res {
        // SAFETY: plain COM calls; a null event context is allowed.
        unsafe {
            for i in 0..self.channels.GetChannelCount()? {
                self.channels.SetChannelVolume(i, volume, std::ptr::null())?;
            }
        }
        Ok(())
    }

    fn report(&self, label: &str) -> Res {
        // SAFETY: plain COM calls.
        let (session, channels) = unsafe {
            let count = self.channels.GetChannelCount()?;
            let channels: Result<Vec<f32>, _> =
                (0..count).map(|i| self.channels.GetChannelVolume(i)).collect();
            (self.simple.GetMasterVolume()?, channels?)
        };
        println!("{label:<38} session {session}, channels {channels:?}, captured peak {:.8}", self.peak()?);
        Ok(())
    }

    /// Loudest captured sample over a quarter second, after the volume settled.
    fn peak(&self) -> Res<f32> {
        sleep(Duration::from_millis(300));
        let mut client = AudioClient::new_application_loopback_client(self.child.id(), true)?;
        let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
        client.initialize_client(&format(), Direction::Capture, mode, None)?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        let mut queue = VecDeque::new();
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(250) {
            let _ = event.wait_for_event(100);
            while capture.get_next_packet_size()?.unwrap_or(0) > 0 {
                capture.read_from_device_to_deque(&mut queue)?;
            }
        }
        let bytes: Vec<u8> = queue.into();
        Ok(bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).abs())
            .fold(0.0, f32::max))
    }

    fn stop(mut self) -> Res {
        self.child.kill()?;
        self.child.wait()?;
        sleep(Duration::from_millis(500));
        Ok(())
    }
}

fn main() -> Res {
    initialize_mta().ok()?;
    if std::env::args().nth(1).as_deref() == Some("play") {
        return play();
    }
    let player = Player::start()?;
    player.report("first start")?;
    player.set_channels(0.001)?;
    player.report("channels at 0.001")?;
    // SAFETY: plain COM call; a null event context is allowed.
    unsafe { player.simple.SetMasterVolume(0.5, std::ptr::null())? };
    player.report("channels at 0.001, session at 0.5")?;
    unsafe { player.simple.SetMasterVolume(1.0, std::ptr::null())? };
    player.stop()?;

    let player = Player::start()?;
    player.report("closed at 0.001, started again")?;
    player.set_channels(1.0)?;
    player.report("channels back at 1.0")?;
    player.stop()
}
