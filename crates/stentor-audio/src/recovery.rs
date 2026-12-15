use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use stentor_core::{load_json, save_json, BOOST_SESSION_VOLUME};

use crate::{list_sessions, set_session_state, AudioError, SessionInfo};

/// The volume a session had before Stentor changed it. Mute is not saved because
/// Stentor does not change it while boosting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecoveryEntry {
    pub exe: PathBuf,
    pub device_id: String,
    pub instance_id: String,
    pub volume: f32,
    /// Lowest volume that ducking gives the session. `None` while boosted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ducked_to: Option<f32>,
}

/// Volumes that must be given back, mirrored to a file on every change so that
/// they survive a crash (D-006).
pub struct Recovery {
    path: PathBuf,
    entries: Vec<RecoveryEntry>,
}

impl Recovery {
    /// Reads the file. A missing file means nothing to restore; an unreadable
    /// one is kept next to it as `.bad`.
    pub fn open(path: &Path) -> Result<Self, AudioError> {
        Ok(Self { path: path.to_owned(), entries: load_json(path)? })
    }

    pub fn entries(&self) -> &[RecoveryEntry] {
        &self.entries
    }

    /// Saves the original volume. Call before changing it. A session that is
    /// already saved keeps its first value.
    pub fn remember(&mut self, entry: RecoveryEntry) -> Result<(), AudioError> {
        if self.entries.iter().any(|e| e.instance_id == entry.instance_id) {
            return Ok(());
        }
        let mut entries = self.entries.clone();
        entries.push(entry);
        self.replace(entries)
    }

    /// [`remember`](Self::remember), but for a volume that still moves with the
    /// slider: the new entry replaces the old one.
    pub(crate) fn update(&mut self, entry: RecoveryEntry) -> Result<(), AudioError> {
        let mut entries = self.entries.clone();
        match entries.iter_mut().find(|e| e.instance_id == entry.instance_id) {
            Some(old) => *old = entry,
            None => entries.push(entry),
        }
        self.replace(entries)
    }

    /// The fader moved while these sessions are boosted.
    pub(crate) fn move_volumes(&mut self, instance_ids: &[String], volume: f32) -> Result<(), AudioError> {
        let mut entries = self.entries.clone();
        for entry in entries.iter_mut().filter(|e| instance_ids.contains(&e.instance_id)) {
            entry.volume = volume;
        }
        self.replace(entries)
    }

    /// Drops the entry once its volume is given back.
    pub fn forget(&mut self, instance_id: &str) -> Result<(), AudioError> {
        let entries = self.entries.iter().filter(|e| e.instance_id != instance_id).cloned().collect();
        self.replace(entries)
    }

    /// Gives every volume back through `apply`. An entry that fails stays in
    /// [`entries`](Self::entries) for the next attempt and does not stop the
    /// others; an error here means the file could not be written.
    pub fn restore_with(
        &mut self,
        mut apply: impl FnMut(&RecoveryEntry) -> Result<(), AudioError>,
    ) -> Result<(), AudioError> {
        let failed = self.entries.iter().filter(|e| apply(e).is_err()).cloned().collect();
        self.replace(failed)
    }

    /// Gives the volumes back to every program that is running now. Entries of
    /// closed programs stay: Windows will start those programs attenuated.
    pub fn restore_running(&mut self) -> Result<(), AudioError> {
        self.restore_with(|entry| restore_entry(entry, &list_sessions(Some(&entry.device_id))?))
    }

    /// [`restore_running`](Self::restore_running) for one device whose sessions
    /// are at hand, without those that are boosted or ducked right now.
    pub(crate) fn restore_on(
        &mut self,
        device_id: &str,
        sessions: &[SessionInfo],
        held: &[String],
    ) -> Result<(), AudioError> {
        let sessions: Vec<SessionInfo> =
            sessions.iter().filter(|s| !held.contains(&s.instance_id)).cloned().collect();
        self.restore_with(|entry| {
            if entry.device_id != device_id || held.contains(&entry.instance_id) {
                return Err(AudioError::SessionNotFound(entry.instance_id.clone()));
            }
            restore_entry(entry, &sessions)
        })
    }

    /// Gives the volumes back to exactly these sessions. Entries of sessions that
    /// are gone stay, as in [`restore_running`](Self::restore_running). `volume`
    /// replaces the saved one.
    pub(crate) fn restore_sessions(
        &mut self,
        instance_ids: &[String],
        volume: Option<f32>,
    ) -> Result<(), AudioError> {
        for id in instance_ids {
            let Some(entry) = self.entries.iter().find(|e| e.instance_id == *id).cloned() else { continue };
            let Ok(sessions) = list_sessions(Some(&entry.device_id)) else { continue };
            let Some(session) = sessions.iter().find(|s| s.instance_id == *id) else { continue };
            if is_attenuated(session.volume)
                && set_session_state(&entry.device_id, id, volume.unwrap_or(entry.volume), session.muted)
                    .is_err()
            {
                continue;
            }
            self.forget(id)?;
        }
        Ok(())
    }

    /// Writes the file first, so memory never claims more than the disk holds.
    fn replace(&mut self, entries: Vec<RecoveryEntry>) -> Result<(), AudioError> {
        if entries == self.entries {
            return Ok(());
        }
        save_json(&self.path, &entries)?;
        self.entries = entries;
        Ok(())
    }
}

fn restore_entry(entry: &RecoveryEntry, sessions: &[SessionInfo]) -> Result<(), AudioError> {
    let found = sessions_to_restore(entry, sessions)
        .ok_or_else(|| AudioError::SessionNotFound(entry.instance_id.clone()))?;
    for session in found {
        set_session_state(&session.device_id, &session.instance_id, entry.volume, session.muted)?;
    }
    Ok(())
}

/// Sessions whose volume this entry must give back, or `None` when the program
/// is not running and the entry has to wait.
///
/// The instance identifier contains the pid, so a restarted program is found by
/// its exe. Windows starts it at the attenuated volume it closed with. A session
/// at any other volume was already set by someone else and is left alone.
fn sessions_to_restore<'a>(
    entry: &RecoveryEntry,
    sessions: &'a [SessionInfo],
) -> Option<Vec<&'a SessionInfo>> {
    let mut found: Vec<&SessionInfo> =
        sessions.iter().filter(|s| s.instance_id == entry.instance_id).collect();
    if found.is_empty() {
        found = sessions.iter().filter(|s| s.exe == entry.exe).collect();
    }
    if found.is_empty() {
        return None;
    }
    found.retain(|s| is_ours(s.volume, entry.volume, entry.ducked_to));
    Some(found)
}

/// Whether the session is at the volume Stentor sets while boosting.
pub(crate) fn is_attenuated(volume: f32) -> bool {
    (volume - BOOST_SESSION_VOLUME).abs() < BOOST_SESSION_VOLUME / 2.0
}

/// Whether Stentor, and not the user, left a session at the volume `now`.
pub(crate) fn is_ours(now: f32, original: f32, ducked_to: Option<f32>) -> bool {
    const ROUNDING: f32 = 0.001;
    is_attenuated(now) || ducked_to.is_some_and(|low| now > low - ROUNDING && now < original - ROUNDING)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, exe: &str, volume: f32) -> SessionInfo {
        SessionInfo {
            pid: 1,
            exe: PathBuf::from(exe),
            device_id: "device".into(),
            instance_id: id.into(),
            volume,
            muted: false,
            active: true,
        }
    }

    const PLAYER: &str = r"C:\Музыка\player.exe";

    fn ids(entry: &RecoveryEntry, sessions: &[SessionInfo]) -> Option<Vec<String>> {
        Some(sessions_to_restore(entry, sessions)?.iter().map(|s| s.instance_id.clone()).collect())
    }

    #[test]
    fn attenuated_session_is_restored() {
        let sessions =
            [session("a", PLAYER, BOOST_SESSION_VOLUME), session("b", PLAYER, BOOST_SESSION_VOLUME)];
        assert_eq!(ids(&entry("a", 0.3), &sessions), Some(vec!["a".into()]));
    }

    #[test]
    fn restarted_program_is_found_by_exe() {
        let sessions = [
            session("new", PLAYER, BOOST_SESSION_VOLUME),
            session("other", r"C:\other.exe", BOOST_SESSION_VOLUME),
        ];
        assert_eq!(ids(&entry("old", 0.3), &sessions), Some(vec!["new".into()]));
    }

    #[test]
    fn volume_changed_by_the_user_is_left_alone() {
        for volume in [0.0, 0.01, 0.5] {
            assert_eq!(ids(&entry("a", 0.3), &[session("a", PLAYER, volume)]), Some(vec![]));
            assert_eq!(ids(&entry("old", 0.3), &[session("new", PLAYER, volume)]), Some(vec![]));
        }
    }

    #[test]
    fn ducked_session_is_restored_from_anywhere_on_the_way() {
        let ducked = RecoveryEntry { ducked_to: Some(0.24), ..entry("a", 0.8) };
        for volume in [0.24, 0.5, 0.79] {
            assert_eq!(ids(&ducked, &[session("a", PLAYER, volume)]), Some(vec!["a".into()]), "{volume}");
        }
        for volume in [0.1, 0.8, 1.0] {
            assert_eq!(ids(&ducked, &[session("a", PLAYER, volume)]), Some(vec![]), "{volume}");
        }
    }

    #[test]
    fn closed_program_waits() {
        assert_eq!(ids(&entry("a", 0.3), &[session("x", r"C:\other.exe", 0.5)]), None);
    }

    fn entry(id: &str, volume: f32) -> RecoveryEntry {
        RecoveryEntry {
            exe: PathBuf::from(r"C:\Музыка\player.exe"),
            device_id: "device".into(),
            instance_id: id.into(),
            volume,
            ducked_to: None,
        }
    }

    fn temp() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        // The folder does not exist yet, as on the first start.
        let path = dir.path().join("stentor").join("recovery.json");
        (dir, path)
    }

    #[test]
    fn entry_survives_reopening() {
        let (_dir, path) = temp();
        Recovery::open(&path).unwrap().remember(entry("a", 0.3)).unwrap();
        assert_eq!(Recovery::open(&path).unwrap().entries(), [entry("a", 0.3)]);
    }

    #[test]
    fn first_remembered_volume_wins() {
        let (_dir, path) = temp();
        let mut recovery = Recovery::open(&path).unwrap();
        recovery.remember(entry("a", 0.3)).unwrap();
        recovery.remember(entry("a", 0.001)).unwrap();
        assert_eq!(recovery.entries(), [entry("a", 0.3)]);
        assert_eq!(Recovery::open(&path).unwrap().entries(), [entry("a", 0.3)]);
    }

    #[test]
    fn forgotten_entry_is_gone_from_the_file() {
        let (_dir, path) = temp();
        let mut recovery = Recovery::open(&path).unwrap();
        recovery.remember(entry("a", 0.3)).unwrap();
        recovery.remember(entry("b", 0.4)).unwrap();
        recovery.forget("a").unwrap();
        assert_eq!(Recovery::open(&path).unwrap().entries(), [entry("b", 0.4)]);
    }

    #[test]
    fn failed_restore_keeps_only_its_own_entry() {
        let (_dir, path) = temp();
        let mut recovery = Recovery::open(&path).unwrap();
        recovery.remember(entry("gone", 0.3)).unwrap();
        recovery.remember(entry("here", 0.4)).unwrap();
        let mut restored = Vec::new();
        recovery
            .restore_with(|e| {
                if e.instance_id == "gone" {
                    return Err(AudioError::SessionNotFound(e.instance_id.clone()));
                }
                restored.push(e.volume);
                Ok(())
            })
            .unwrap();
        assert_eq!(restored, [0.4]);
        assert_eq!(recovery.entries(), [entry("gone", 0.3)]);
        assert_eq!(Recovery::open(&path).unwrap().entries(), [entry("gone", 0.3)]);
    }

    #[test]
    fn broken_file_is_kept_as_bad() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ not json").unwrap();
        assert!(Recovery::open(&path).unwrap().entries().is_empty());
        assert!(!path.exists());
        assert_eq!(std::fs::read_to_string(path.with_extension("json.bad")).unwrap(), "{ not json");
    }
}
