use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

use crate::AudioError;

/// Closes the handle on drop.
pub(crate) struct OwnedHandle(pub HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is valid and owned by this value.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Drops every pid whose ancestor is also in the list: capturing an ancestor
/// already includes its descendants, and capturing both would double the sound.
pub fn capture_roots(pids: &[u32], parent_of: &HashMap<u32, u32>) -> Vec<u32> {
    let listed: HashSet<u32> = pids.iter().copied().collect();
    let mut seen = HashSet::new();
    pids.iter()
        .copied()
        .filter(|pid| seen.insert(*pid) && !ancestors(*pid, parent_of).iter().any(|a| listed.contains(a)))
        .collect()
}

/// Whether `pid` is `root` or one of its descendants.
pub fn in_tree(pid: u32, root: u32, parent_of: &HashMap<u32, u32>) -> bool {
    pid == root || ancestors(pid, parent_of).contains(&root)
}

/// Parents of `pid` from the nearest up, without `pid` itself. Stops on a cycle.
fn ancestors(pid: u32, parent_of: &HashMap<u32, u32>) -> Vec<u32> {
    let mut found = Vec::new();
    let mut current = pid;
    while let Some(&parent) = parent_of.get(&current) {
        if parent == pid || found.contains(&parent) {
            break;
        }
        found.push(parent);
        current = parent;
    }
    found
}

/// Maps every running process to its parent.
pub fn parent_map() -> Result<HashMap<u32, u32>, AudioError> {
    let mut links = Vec::new();
    // SAFETY: `entry` carries its size as the API requires and outlives the calls.
    unsafe {
        let snapshot = OwnedHandle(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?);
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut next = Process32FirstW(snapshot.0, &mut entry);
        while next.is_ok() {
            links.push((entry.th32ProcessID, entry.th32ParentProcessID));
            next = Process32NextW(snapshot.0, &mut entry);
        }
        if let Err(e) = next {
            if e.code() != ERROR_NO_MORE_FILES.to_hresult() {
                return Err(e.into());
            }
        }
    }
    let created: HashMap<u32, u64> =
        links.iter().filter_map(|&(pid, _)| Some((pid, creation_time(pid)?))).collect();
    Ok(links
        .into_iter()
        .filter(|(pid, parent)| is_real_parent(created.get(parent).copied(), created.get(pid).copied()))
        .collect())
}

/// Windows keeps the parent pid after the parent exits and may give that pid
/// to a new, unrelated process. A real parent is never younger than its child.
/// An unreadable time proves nothing, so the link stays.
fn is_real_parent(parent_created: Option<u64>, child_created: Option<u64>) -> bool {
    match (parent_created, child_created) {
        (Some(parent), Some(child)) => parent <= child,
        _ => true,
    }
}

fn creation_time(pid: u32) -> Option<u64> {
    let mut created = FILETIME::default();
    let (mut exited, mut kernel, mut user) = (created, created, created);
    // SAFETY: the handle is valid until dropped; the pointers outlive the call.
    unsafe {
        let process = OwnedHandle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        GetProcessTimes(process.0, &mut created, &mut exited, &mut kernel, &mut user).ok()?;
    }
    Some(u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_of_a_listed_process_is_dropped() {
        assert_eq!(capture_roots(&[10, 20], &HashMap::from([(20, 10)])), [10]);
        assert_eq!(capture_roots(&[20, 10], &HashMap::from([(20, 10)])), [10]);
    }

    #[test]
    fn grandchild_behind_a_silent_process_is_dropped() {
        assert_eq!(capture_roots(&[10, 30], &HashMap::from([(30, 20), (20, 10)])), [10]);
    }

    #[test]
    fn independent_processes_stay() {
        assert_eq!(capture_roots(&[10, 20], &HashMap::from([(10, 1), (20, 1)])), [10, 20]);
    }

    #[test]
    fn repeated_pid_is_returned_once() {
        assert_eq!(capture_roots(&[10, 10], &HashMap::new()), [10]);
    }

    #[test]
    fn parent_cycle_does_not_hang() {
        let cycle = HashMap::from([(10, 20), (20, 10), (0, 0)]);
        assert_eq!(capture_roots(&[10, 0], &cycle), [10, 0]);
        assert!(!in_tree(10, 99, &cycle));
    }

    #[test]
    fn tree_contains_the_root_and_its_descendants_only() {
        let parents = HashMap::from([(30, 20), (20, 10), (40, 1)]);
        assert!(in_tree(10, 10, &parents));
        assert!(in_tree(30, 10, &parents));
        assert!(!in_tree(40, 10, &parents));
        assert!(!in_tree(10, 30, &parents));
    }

    #[test]
    fn reused_parent_pid_is_not_a_parent() {
        assert!(is_real_parent(Some(1), Some(2)));
        assert!(!is_real_parent(Some(3), Some(2)));
        assert!(is_real_parent(None, Some(2)));
    }

    #[test]
    fn parent_map_knows_a_child_process() {
        let mut child = std::process::Command::new("cmd")
            .args(["/C", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let parents = parent_map();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(parents.unwrap().get(&child.id()), Some(&std::process::id()));
    }
}
