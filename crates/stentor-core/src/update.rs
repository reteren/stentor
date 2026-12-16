//! Updates: which GitHub release is newer than the running Stentor, and which of its files is the installer.
//! The download and the run of the installer live with the window (`stentor-gpui`).

use serde::Deserialize;

/// Where releases are published.
pub const RELEASES: &str = "https://api.github.com/repos/reteren/stentor/releases/latest";

/// A release to install.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    /// The installer's file name, `Stentor_<version>_x64-setup.exe`.
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lowercase hex, when GitHub gave one.
    pub sha256: Option<String>,
}

#[derive(Deserialize)]
struct Latest {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
}

/// `1.2.3` or `v1.2.3` as numbers.
pub fn parse_version(text: &str) -> Option<(u32, u32, u32)> {
    let text = text.trim().trim_start_matches(['v', 'V']);
    let mut parts = text.split('.').map(|p| p.parse::<u32>().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(version)
}

/// The release in GitHub's answer for `releases/latest`, if it is newer than `current` and carries its
/// installer. Drafts, pre-releases and files from anywhere but GitHub are not taken.
pub fn newer_release(answer: &str, current: &str) -> Result<Option<Release>, String> {
    let latest: Latest = serde_json::from_str(answer).map_err(|e| format!("bad release answer: {e}"))?;
    if latest.draft || latest.prerelease {
        return Ok(None);
    }
    let (Some(theirs), Some(ours)) = (parse_version(&latest.tag_name), parse_version(current)) else {
        return Ok(None);
    };
    if theirs <= ours {
        return Ok(None);
    }
    let version = format!("{}.{}.{}", theirs.0, theirs.1, theirs.2);
    let name = format!("Stentor_{version}_x64-setup.exe");
    let Some(asset) = latest.assets.into_iter().find(|a| a.name == name) else {
        return Ok(None);
    };
    if !asset.browser_download_url.starts_with("https://github.com/") {
        return Ok(None);
    }
    let sha256 = asset
        .digest
        .and_then(|d| d.strip_prefix("sha256:").map(str::to_ascii_lowercase))
        .filter(|hex| hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit()));
    Ok(Some(Release { version, name, url: asset.browser_download_url, size: asset.size, sha256 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(tag: &str, asset: &str) -> String {
        format!(
            r#"{{"tag_name":"{tag}","draft":false,"prerelease":false,"assets":[
                {{"name":"notes.txt","browser_download_url":"https://github.com/reteren/stentor/releases/download/{tag}/notes.txt","size":3}},
                {{"name":"{asset}","browser_download_url":"https://github.com/reteren/stentor/releases/download/{tag}/{asset}","size":6300000,
                  "digest":"sha256:ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789"}}]}}"#
        )
    }

    #[test]
    fn versions_read_with_or_without_v() {
        assert_eq!(parse_version("v1.1.10"), Some((1, 1, 10)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1.2.x"), None);
    }

    #[test]
    fn a_newer_release_gives_its_installer() {
        let release =
            newer_release(&answer("v1.1.10", "Stentor_1.1.10_x64-setup.exe"), "1.1.9").unwrap().unwrap();
        assert_eq!(release.version, "1.1.10");
        assert_eq!(release.name, "Stentor_1.1.10_x64-setup.exe");
        assert!(release.url.ends_with("/v1.1.10/Stentor_1.1.10_x64-setup.exe"));
        assert_eq!(release.size, 6_300_000);
        assert_eq!(
            release.sha256.as_deref(),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
    }

    #[test]
    fn the_same_or_older_release_gives_nothing() {
        assert_eq!(newer_release(&answer("v1.1.3", "Stentor_1.1.3_x64-setup.exe"), "1.1.3").unwrap(), None);
        assert_eq!(newer_release(&answer("v1.0.9", "Stentor_1.0.9_x64-setup.exe"), "1.1.3").unwrap(), None);
    }

    #[test]
    fn a_release_without_its_installer_gives_nothing() {
        assert_eq!(newer_release(&answer("v1.2.0", "Stentor_1.1.0_x64-setup.exe"), "1.1.3").unwrap(), None);
    }

    #[test]
    fn drafts_prereleases_and_other_hosts_are_not_taken() {
        let pre = answer("v1.2.0", "Stentor_1.2.0_x64-setup.exe")
            .replace(r#""prerelease":false"#, r#""prerelease":true"#);
        assert_eq!(newer_release(&pre, "1.1.3").unwrap(), None);
        let elsewhere = answer("v1.2.0", "Stentor_1.2.0_x64-setup.exe")
            .replace("https://github.com/", "https://evil.example/");
        assert_eq!(newer_release(&elsewhere, "1.1.3").unwrap(), None);
        assert!(newer_release("not json", "1.1.3").is_err());
    }
}
