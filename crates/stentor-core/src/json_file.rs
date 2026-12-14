use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::path::Path;

use serde::{de::DeserializeOwned, Serialize};

/// Reads a JSON file. A missing file gives the default; an unreadable one is
/// kept next to it as `.bad` and gives the default too.
pub fn load_json<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(e),
    };
    serde_json::from_slice(&bytes).or_else(|_| {
        fs::rename(path, path.with_extension("json.bad"))?;
        Ok(T::default())
    })
}

/// Writes a JSON file through a temporary one, so a crash never leaves half of it.
pub fn save_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("json.tmp");
    let mut file = File::create(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(value)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)
}
