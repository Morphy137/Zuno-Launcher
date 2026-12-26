//! Zuno's own updates: the latest release published on GitHub and its installer. The request says
//! nothing about the user, and an installer runs only when its size and SHA-256 are the ones GitHub
//! publishes for it. Nothing here runs by itself.

use std::{
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::net::http::{self, Request};

/// Pre-releases and drafts are never "latest".
const LATEST: &str = "https://api.github.com/repos/Morphy137/Zuno-Launcher/releases/latest";
/// Where the installers of this repository live; nothing else is downloaded.
const DOWNLOADS: &str = "https://github.com/Morphy137/Zuno-Launcher/releases/download/";
const INSTALLER_SUFFIX: &str = "_x64-setup.exe";
/// Many times the size of an installer today.
const MAX_INSTALLER: usize = 64 * 1024 * 1024;
/// Dev only: another release feed, for a Zuno run with `ZUNO_ISOLATED`.
const DEV_FEED: &str = "ZUNO_UPDATE_FEED";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u32, u32, u32);

impl Version {
    /// `1.2.3` or `v1.2.3`; anything longer (`-beta`) is not a version Zuno updates to.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text
            .strip_prefix('v')
            .unwrap_or(text)
            .split('.')
            .map(|part| part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse::<u32>().ok()).flatten());
        let version = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(version)
    }

    /// The running Zuno.
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).expect("the package version")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    url: String,
    size: u64,
    sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    Network(http::Error),
    /// GitHub answered with this status.
    Status(u16),
    /// The answer is not a release with an installer Zuno can check.
    Unusable,
    /// The file is not the published one.
    Damaged,
    File(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(e) => e.fmt(f),
            Self::Status(status) => write!(f, "GitHub answered {status}"),
            Self::Unusable => f.write_str("the release has no installer that can be checked"),
            Self::Damaged => f.write_str("the installer is not the published one"),
            Self::File(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for Error {}

fn dev_feed() -> Option<String> {
    std::env::var_os("ZUNO_ISOLATED")?;
    std::env::var(DEV_FEED).ok()
}

/// Only an installed Zuno updates itself: not a build run from its source folder.
pub fn is_supported() -> bool {
    if dev_feed().is_some() {
        return true;
    }
    let here = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    let installed = crate::platform::installed_dir();
    !cfg!(debug_assertions)
        && matches!((here, installed), (Some(here), Some(installed))
            if here.as_os_str().eq_ignore_ascii_case(installed.as_os_str()))
}

/// Asks GitHub for the latest release. Blocks.
pub fn latest() -> Result<Release, Error> {
    let feed = dev_feed();
    let downloads = if feed.is_some() { "http://127.0.0.1:" } else { DOWNLOADS };
    let request = Request::get(feed.as_deref().unwrap_or(LATEST))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    let answer = http::send(&request).map_err(Error::Network)?;
    if !answer.is_success() {
        return Err(Error::Status(answer.status));
    }
    parse(&answer.body, downloads).ok_or(Error::Unusable)
}

fn parse(body: &[u8], downloads: &str) -> Option<Release> {
    #[derive(Deserialize)]
    struct Answer {
        tag_name: String,
        assets: Vec<Asset>,
    }
    #[derive(Deserialize)]
    struct Asset {
        name: String,
        size: u64,
        browser_download_url: String,
        digest: Option<String>,
    }
    let answer: Answer = serde_json::from_slice(body).ok()?;
    let version = Version::parse(&answer.tag_name)?;
    let asset = answer.assets.into_iter().find(|a| a.name.ends_with(INSTALLER_SUFFIX))?;
    let sha256 = asset.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let usable = asset.browser_download_url.starts_with(downloads)
        && sha256.len() == 64
        && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    usable.then_some(Release { version, url: asset.browser_download_url, size: asset.size, sha256 })
}

/// `%LOCALAPPDATA%\Zuno\updates`: the installer and what was tried last.
pub fn dir() -> Option<PathBuf> {
    crate::catalog::CatalogCache::default_dir().map(|dir| dir.join("updates"))
}

/// Removes the installer and the note of an update that worked.
pub fn clean() {
    if let Some(dir) = dir() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

impl Release {
    fn is_whole(&self, installer: &[u8]) -> bool {
        installer.len() as u64 == self.size && sha256(installer).as_deref() == Some(self.sha256.as_str())
    }

    /// Downloads the installer into `dir`, unless the last run already did. Blocks.
    pub fn download(&self, dir: &Path) -> Result<PathBuf, Error> {
        let path = dir.join(format!("Zuno_{}{INSTALLER_SUFFIX}", self.version));
        if std::fs::read(&path).is_ok_and(|bytes| self.is_whole(&bytes)) {
            return Ok(path);
        }
        let request = Request::get(self.url.as_str()).max_body(MAX_INSTALLER).timeout(Duration::from_secs(60));
        let answer = http::send(&request).map_err(Error::Network)?;
        if !answer.is_success() {
            return Err(Error::Status(answer.status));
        }
        if !self.is_whole(&answer.body) {
            return Err(Error::Damaged);
        }
        std::fs::create_dir_all(dir)
            .and_then(|()| crate::fsutil::write_atomic(&path, &answer.body))
            .map_err(|e| Error::File(e.to_string()))?;
        Ok(path)
    }

    /// Runs the installer, which closes Zuno and opens the new one. Returns only when it could not:
    /// the file is checked again, since time may have passed since the download.
    pub fn install(&self, installer: &Path) -> Error {
        if !std::fs::read(installer).is_ok_and(|bytes| self.is_whole(&bytes)) {
            return Error::Damaged;
        }
        match Command::new(installer).args(["/S", "/UPDATE", "/R"]).status() {
            Ok(status) => Error::File(format!("the installer ended with {status}")),
            Err(e) => Error::File(e.to_string()),
        }
    }
}

/// Written before the installer runs, read by the Zuno that starts next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attempt {
    pub version: String,
    /// The window was open and comes back with the new version.
    #[serde(default)]
    pub reopen: bool,
}

impl Attempt {
    fn file(dir: &Path) -> PathBuf {
        dir.join("attempt.json")
    }

    pub fn save(&self, dir: &Path) -> Result<(), Error> {
        let json = serde_json::to_vec(self).map_err(|e| Error::File(e.to_string()))?;
        crate::fsutil::write_atomic(&Self::file(dir), &json).map_err(|e| Error::File(e.to_string()))
    }

    pub fn load(dir: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(Self::file(dir)).ok()?).ok()
    }

    /// The running Zuno is the one that was being installed (or a newer one).
    pub fn worked(&self) -> bool {
        Version::parse(&self.version).is_some_and(|version| version <= Version::current())
    }
}

/// Lower-case hex, by the cryptography of Windows.
#[cfg(windows)]
fn sha256(bytes: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
    let mut hash = [0u8; 32];
    // SAFETY: the pseudo-handle needs no opening and both buffers outlive the call.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, bytes, &mut hash) }.is_ok().then(|| {
        hash.iter().fold(String::with_capacity(64), |mut text, byte| {
            use std::fmt::Write as _;
            let _ = write!(text, "{byte:02x}");
            text
        })
    })
}

#[cfg(not(windows))]
fn sha256(_: &[u8]) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn answer(tag: &str, name: &str, url: &str, digest: &str) -> Vec<u8> {
        format!(
            r#"{{"tag_name":"{tag}","assets":[{{"name":"notes.txt","size":1,"browser_download_url":"x","digest":null}},
               {{"name":"{name}","size":3,"browser_download_url":"{url}","digest":{digest}}}]}}"#
        )
        .into_bytes()
    }

    #[test]
    fn versions_are_compared_by_number() {
        let v = |text| Version::parse(text).unwrap();
        assert!(v("v0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        assert_eq!(v("v0.4.0").to_string(), "0.4.0");
        for text in ["", "v1", "1.2", "1.2.3.4", "1.2.3-beta", "1.2.+3", "a.b.c", "1..3"] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_release_needs_our_installer_and_its_digest() {
        let url = format!("{DOWNLOADS}v0.5.0/Zuno_0.5.0_x64-setup.exe");
        let (name, digest) = ("Zuno_0.5.0_x64-setup.exe", format!("\"sha256:{ABC}\""));
        let release = parse(&answer("v0.5.0", name, &url, &digest), DOWNLOADS).unwrap();
        assert_eq!((release.version.to_string().as_str(), release.size), ("0.5.0", 3));
        let bad = [
            answer("v0.5.0-rc1", name, &url, &digest),
            answer("v0.5.0", "Zuno.zip", &url, &digest),
            answer("v0.5.0", name, "https://example.com/Zuno_0.5.0_x64-setup.exe", &digest),
            answer("v0.5.0", name, &url, "null"),
            answer("v0.5.0", name, &url, "\"sha256:12\""),
            b"<html>".to_vec(),
        ];
        for body in bad {
            assert_eq!(parse(&body, DOWNLOADS), None);
        }
    }

    #[test]
    fn only_the_published_bytes_are_accepted() {
        assert_eq!(sha256(b"abc").as_deref(), Some(ABC));
        let release = Release { version: Version(9, 0, 0), url: String::new(), size: 3, sha256: ABC.into() };
        assert!(release.is_whole(b"abc"));
        assert!(!release.is_whole(b"abd"));
        assert!(!release.is_whole(b"abcd"));

        let dir = std::env::temp_dir().join(format!("zuno-update-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("Zuno_9.0.0_x64-setup.exe");
        std::fs::write(&file, b"abc").unwrap();
        assert_eq!(release.download(&dir), Ok(file.clone()), "kept from the last run, no network");
        std::fs::write(&file, b"bad").unwrap();
        assert_eq!(release.install(&file), Error::Damaged, "changed since: it never runs");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Run by hand after publishing: every installed Zuno will be offered this release.
    #[test]
    #[ignore = "asks GitHub and downloads the installer"]
    fn the_published_release_can_be_installed() {
        let release = latest().unwrap();
        let dir = std::env::temp_dir().join(format!("zuno-release-test-{}", std::process::id()));
        let file = release.download(&dir).unwrap();
        println!("{} {} bytes", file.display(), release.size);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_attempt_worked_when_that_version_runs() {
        let attempt = |version: String| Attempt { version, reopen: false };
        assert!(attempt(Version::current().to_string()).worked());
        assert!(attempt("0.0.1".into()).worked());
        assert!(!attempt("999.0.0".into()).worked());
        assert!(!attempt("nonsense".into()).worked());
    }
}
