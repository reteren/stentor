//! Updates from GitHub Releases (D-048): a check a minute after start and then twice a day, the installer
//! downloaded over HTTPS with Windows' own WinHTTP and checked against its size and SHA-256, then run
//! silently while the window is closed. The installer ends Stentor the usual way (`--close`, D-026), so
//! boosted programs get their volume back, and starts it again in the tray.
//!
//! Nothing but the version check and the download goes over the network: no telemetry, no identifiers.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use stentor_core::{newer_release, Release, RELEASES};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};

/// No installer is this big; a bigger answer is not one.
const MOST: usize = 64 << 20;

/// Looks for a newer release and downloads its installer into `folder`. Returns the installer, ready to run.
pub fn fetch(folder: &Path) -> Result<Option<PathBuf>, String> {
    let answer = get(RELEASES, 1 << 20)?;
    let answer = String::from_utf8(answer).map_err(|_| "the release answer is not text".to_owned())?;
    let Some(release) = newer_release(&answer, env!("CARGO_PKG_VERSION"))? else {
        clear(folder, None);
        return Ok(None);
    };
    let file = folder.join(&release.name);
    if file.exists() && sound(&fs::read(&file).map_err(|e| e.to_string())?, &release) {
        return Ok(Some(file));
    }
    clear(folder, None);
    let bytes = get(&release.url, MOST)?;
    if !sound(&bytes, &release) {
        return Err(format!("the installer of {} did not match its size or checksum", release.version));
    }
    fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let part = folder.join(format!("{}.part", release.name));
    fs::File::create(&part).and_then(|mut f| f.write_all(&bytes)).map_err(|e| e.to_string())?;
    fs::rename(&part, &file).map_err(|e| e.to_string())?;
    Ok(Some(file))
}

/// Runs the installer silently. It closes this Stentor and starts the new one in the tray.
pub fn install(installer: &Path) -> Result<(), String> {
    std::process::Command::new(installer)
        .args(["/S", "/RELAUNCH"])
        .spawn()
        .map(drop)
        .map_err(|e| format!("the update could not start: {e}"))
}

/// Takes old downloads away, all but `keep`.
pub fn clear(folder: &Path, keep: Option<&Path>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        if keep != Some(entry.path().as_path()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn sound(bytes: &[u8], release: &Release) -> bool {
    if release.size != 0 && bytes.len() as u64 != release.size {
        return false;
    }
    match &release.sha256 {
        Some(hex) => {
            let digest = Sha256::digest(bytes);
            let ours: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            &ours == hex
        }
        None => !bytes.is_empty(),
    }
}

/// A WinHTTP handle that closes itself.
struct Handle(*mut core::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn handle(raw: *mut core::ffi::c_void, what: &str) -> Result<Handle, String> {
    if raw.is_null() {
        Err(format!("{what}: {}", windows::core::Error::from_thread()))
    } else {
        Ok(Handle(raw))
    }
}

/// An HTTPS GET; redirects are followed (GitHub sends downloads to its file host).
fn get(url: &str, most: usize) -> Result<Vec<u8>, String> {
    let rest = url.strip_prefix("https://").ok_or("only https is used")?;
    let (host, path) = rest.split_once('/').map_or((rest, "/".to_owned()), |(h, p)| (h, format!("/{p}")));
    let agent = HSTRING::from(format!("Stentor/{}", env!("CARGO_PKG_VERSION")));
    unsafe {
        let session = handle(
            WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0),
            "WinHTTP",
        )?;
        WinHttpSetTimeouts(session.0, 15_000, 15_000, 30_000, 60_000).map_err(|e| e.to_string())?;
        let connection =
            handle(WinHttpConnect(session.0, &HSTRING::from(host), INTERNET_DEFAULT_HTTPS_PORT, 0), host)?;
        let request = handle(
            WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &HSTRING::from(path),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE,
            ),
            "request",
        )?;
        let headers: Vec<u16> =
            "Accept: application/vnd.github+json, application/octet-stream\r\n".encode_utf16().collect();
        WinHttpSendRequest(request.0, Some(&headers), None, 0, 0, 0).map_err(|e| format!("{host}: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| format!("{host}: {e}"))?;
        let mut status = 0u32;
        let mut length = 4u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut length,
            std::ptr::null_mut(),
        )
        .map_err(|e| e.to_string())?;
        if status != 200 {
            return Err(format!("{host} answered {status}"));
        }
        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available).map_err(|e| e.to_string())?;
            if available == 0 {
                break;
            }
            let start = body.len();
            if start + available as usize > most {
                return Err(format!("{host} sent more than expected"));
            }
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read)
                .map_err(|e| e.to_string())?;
            body.truncate(start + read as usize);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(size: u64, sha256: Option<&str>) -> Release {
        Release {
            version: "1.2.0".into(),
            name: "Stentor_1.2.0_x64-setup.exe".into(),
            url: "https://github.com/x".into(),
            size,
            sha256: sha256.map(str::to_owned),
        }
    }

    #[test]
    fn a_download_must_match_its_size_and_checksum() {
        // SHA-256 of "abc".
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(sound(b"abc", &release(3, Some(abc))));
        assert!(!sound(b"abd", &release(3, Some(abc))));
        assert!(!sound(b"abc", &release(4, Some(abc))));
        assert!(sound(b"abc", &release(3, None)));
        assert!(!sound(b"", &release(0, None)));
    }
}

#[cfg(test)]
mod network {
    /// Over the real network, so only on demand: `cargo test -p stentor-gpui -- --ignored network`.
    #[test]
    #[ignore]
    fn github_answers_and_its_downloads_follow_the_redirect() {
        let answer = super::get("https://api.github.com/repos/cli/cli/releases/latest", 1 << 20).unwrap();
        assert!(String::from_utf8(answer).unwrap().contains("tag_name"));
        let file =
            super::get("https://github.com/cli/cli/releases/download/v2.0.0/gh_2.0.0_checksums.txt", 1 << 20)
                .unwrap();
        assert!(String::from_utf8(file).unwrap().contains("gh_2.0.0_"));
        assert!(
            super::get("https://api.github.com/repos/cli/cli/releases/tags/no-such-tag", 1 << 20).is_err()
        );
    }
}
