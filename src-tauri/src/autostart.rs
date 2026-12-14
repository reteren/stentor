//! Starting with Windows. The registry is the only truth, so a change made in
//! Task Manager or the Windows settings is respected.

use std::path::Path;

use windows_registry::{Key, Result, CURRENT_USER};

/// Tells the program that nobody asked for its window.
pub const FLAG: &str = "--autostart";

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager keeps what the user turned off there. An odd first byte
/// means off; without an entry the program starts.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

pub struct Autostart {
    run: Key,
    approved: Key,
    name: String,
}

impl Autostart {
    pub fn open(name: &str) -> Result<Self> {
        Self::open_in(CURRENT_USER, name)
    }

    fn open_in(root: &Key, name: &str) -> Result<Self> {
        Ok(Self { run: root.create(RUN)?, approved: root.create(APPROVED)?, name: name.to_owned() })
    }

    pub fn is_on(&self) -> bool {
        let refused = self
            .approved
            .get_value(&self.name)
            .is_ok_and(|value| value.first().is_some_and(|first| first % 2 == 1));
        self.run.get_string(&self.name).is_ok() && !refused
    }

    pub fn turn_on(&self, exe: &Path) -> Result<()> {
        self.run.set_string(&self.name, command(exe))?;
        self.remove(&self.approved)
    }

    pub fn turn_off(&self) -> Result<()> {
        self.remove(&self.run)?;
        self.remove(&self.approved)
    }

    /// The exe may have moved since the last start.
    pub fn update_path(&self, exe: &Path) -> Result<()> {
        match self.run.get_string(&self.name) {
            Ok(old) if old != command(exe) => self.run.set_string(&self.name, command(exe)),
            _ => Ok(()),
        }
    }

    fn remove(&self, key: &Key) -> Result<()> {
        if key.get_value(&self.name).is_ok() {
            key.remove_value(&self.name)?;
        }
        Ok(())
    }
}

fn command(exe: &Path) -> String {
    format!("\"{}\" {FLAG}", exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_registry::Type;

    /// A registry of its own, so that the tests never touch the real one.
    struct TestRoot(String);

    impl TestRoot {
        fn new(name: &str) -> Self {
            Self(format!(r"Software\stentor-test-{name}-{}", std::process::id()))
        }

        fn autostart(&self) -> Autostart {
            Autostart::open_in(&CURRENT_USER.create(&self.0).unwrap(), "Stentor").unwrap()
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = CURRENT_USER.remove_tree(&self.0);
        }
    }

    #[test]
    fn turns_on_and_off() {
        let root = TestRoot::new("switch");
        let autostart = root.autostart();
        assert!(!autostart.is_on());
        autostart.turn_on(Path::new(r"C:\My Apps\stentor.exe")).unwrap();
        assert!(autostart.is_on());
        assert_eq!(autostart.run.get_string("Stentor").unwrap(), r#""C:\My Apps\stentor.exe" --autostart"#);
        autostart.turn_off().unwrap();
        autostart.turn_off().unwrap();
        assert!(!autostart.is_on());
    }

    #[test]
    fn task_manager_has_the_last_word() {
        let root = TestRoot::new("approved");
        let autostart = root.autostart();
        autostart.turn_on(Path::new("stentor.exe")).unwrap();
        autostart.approved.set_bytes("Stentor", Type::Bytes, &[2, 0, 0, 0]).unwrap();
        assert!(autostart.is_on());
        autostart.approved.set_bytes("Stentor", Type::Bytes, &[3, 0, 0, 0]).unwrap();
        assert!(!autostart.is_on());
        autostart.update_path(Path::new("moved.exe")).unwrap();
        assert!(!autostart.is_on());
        autostart.turn_on(Path::new("stentor.exe")).unwrap();
        assert!(autostart.is_on());
    }

    #[test]
    fn moved_exe_is_followed_only_when_on() {
        let root = TestRoot::new("moved");
        let autostart = root.autostart();
        autostart.update_path(Path::new("new.exe")).unwrap();
        assert!(!autostart.is_on());
        autostart.turn_on(Path::new("old.exe")).unwrap();
        autostart.update_path(Path::new("new.exe")).unwrap();
        assert_eq!(autostart.run.get_string("Stentor").unwrap(), r#""new.exe" --autostart"#);
    }
}
