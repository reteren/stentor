use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};

use crate::process_tree::OwnedHandle;
use crate::sessions::exe_path;
use crate::{parent_map, AudioError, Recovery};

/// How long the guards get to give the volumes back after their mixer ended.
const GUARD_TIME: Duration = Duration::from_secs(5);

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

/// Ends every other running copy of this exe and leaves no program quieter
/// than it was. For the uninstaller: it would kill the guards together with
/// the mixer, and nobody would give the volumes back.
///
/// The mixers end first; their guards see that and restore, then end too.
/// Whatever is still in the recovery file afterwards is restored here.
/// Returns how many mixers were ended.
pub fn stop_mixers(recovery_file: &Path) -> Result<usize, AudioError> {
    let me = std::process::id();
    let exe = std::env::current_exe()?;
    let parent_of = parent_map()?;
    let copies: Vec<u32> = parent_of
        .keys()
        .copied()
        .filter(|&pid| pid != me && exe_path(pid).is_ok_and(|path| same_file(&path, &exe)))
        .collect();
    // A guard is started by its mixer.
    let mixers: Vec<u32> = copies
        .iter()
        .copied()
        .filter(|pid| !parent_of.get(pid).is_some_and(|p| copies.contains(p)))
        .collect();
    let mut waiting = Vec::new();
    // SAFETY: plain calls; the handles are closed on drop.
    unsafe {
        for &pid in &copies {
            if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) {
                let process = OwnedHandle(process);
                if mixers.contains(&pid) {
                    let _ = TerminateProcess(process.0, 1);
                }
                waiting.push(process);
            }
        }
        let start = Instant::now();
        for process in &waiting {
            let left = GUARD_TIME.saturating_sub(start.elapsed());
            WaitForSingleObject(process.0, left.as_millis() as u32);
        }
    }
    wasapi::initialize_mta().ok()?;
    Recovery::open(recovery_file)?.restore_running()?;
    Ok(mixers.len())
}

fn same_file(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}
