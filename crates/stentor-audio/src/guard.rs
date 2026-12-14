use std::path::Path;

use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE};

use crate::process_tree::OwnedHandle;
use crate::{AudioError, Recovery};

/// Waits until the mixer process ends and gives back the volumes it left
/// behind. After a normal exit the file is empty and nothing happens.
pub fn restore_after_exit(mixer_pid: u32, recovery_file: &Path) -> Result<(), AudioError> {
    // SAFETY: plain calls; the handle is closed on drop. If the process cannot
    // be opened, it is already gone.
    unsafe {
        if let Ok(mixer) = OpenProcess(PROCESS_SYNCHRONIZE, false, mixer_pid) {
            let mixer = OwnedHandle(mixer);
            WaitForSingleObject(mixer.0, INFINITE);
        }
    }
    wasapi::initialize_mta().ok()?;
    Recovery::open(recovery_file)?.restore_running()
}
