use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle as StdHandle};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, OpenProcess, SetEvent, SetThreadPriority, WaitForMultipleObjects,
    INFINITE, PROCESS_SYNCHRONIZE, THREAD_PRIORITY_TIME_CRITICAL,
};

use crate::process_tree::OwnedHandle;
use crate::recovery::is_ours;
use crate::{AudioError, SessionInfo, SessionVolume};

/// Gives the volume back at the moment a boosted or ducked program exits.
///
/// Windows remembers the volume a program closed with, and there is less than
/// a millisecond to correct it (`docs/RESEARCH.md`). It usually works but not
/// always, so the recovery entry must stay until the program is seen again.
pub(crate) struct CloseGuard {
    cancel: StdHandle,
    /// Volume to give back and the lowest ducked one.
    target: Arc<Mutex<(f32, Option<f32>)>>,
    thread: Option<JoinHandle<()>>,
}

impl CloseGuard {
    /// Start before changing the volume. `volume` is the one to give back,
    /// `ducked_to` the lowest one that ducking will set.
    pub fn start(session: &SessionInfo, volume: f32, ducked_to: Option<f32>) -> Result<Self, AudioError> {
        let target = Arc::new(Mutex::new((volume, ducked_to)));
        let target_for_thread = target.clone();
        // SAFETY: plain call; the new handle is owned by `cancel` alone.
        let cancel =
            unsafe { StdHandle::from_raw_handle(CreateEventW(None, true, false, PCWSTR::null())?.0) };
        let cancel_for_thread = cancel.try_clone()?;
        let session = session.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = std::thread::Builder::new().name("stentor-close".into()).spawn(move || {
            let opened = wasapi::initialize_mta().ok().map_err(AudioError::from).and_then(|()| {
                let held = SessionVolume::open(&session.device_id, &session.instance_id)?;
                // SAFETY: plain call; the handle is closed on drop.
                let process = OwnedHandle(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, session.pid)? });
                Ok((held, process))
            });
            let (held, process) = match opened {
                Ok(opened) => opened,
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            // SAFETY: both handles stay open until the thread ends.
            let exited = unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                let _ = ready_tx.send(Ok(()));
                let events = [process.0, HANDLE(cancel_for_thread.as_raw_handle())];
                WaitForMultipleObjects(&events, false, INFINITE) == WAIT_OBJECT_0
            };
            let (volume, ducked_to) = *target_for_thread.lock().unwrap_or_else(PoisonError::into_inner);
            if exited && held.get().is_ok_and(|(now, _)| is_ours(now, volume, ducked_to)) {
                let _ = held.set_volume(volume);
            }
        })?;
        ready_rx.recv().unwrap_or(Err(AudioError::ThreadPanicked))?;
        Ok(Self { cancel, target, thread: Some(thread) })
    }

    /// The slider moved meanwhile.
    pub fn update(&self, volume: f32, ducked_to: Option<f32>) {
        *self.target.lock().unwrap_or_else(PoisonError::into_inner) = (volume, ducked_to);
    }
}

impl Drop for CloseGuard {
    fn drop(&mut self) {
        // SAFETY: the event is open until this value is gone.
        let _ = unsafe { SetEvent(HANDLE(self.cancel.as_raw_handle())) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
