//! Secrets in Windows Credential Manager (`CredRead` / `CredWrite` / `CredDelete`): tokens never
//! touch the config, an export or the repo. Generic credentials, kept for this user only.

use windows::{
    Win32::Security::Credentials::{
        CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
    },
    core::{HSTRING, PWSTR},
};

/// Longest secret Credential Manager stores (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
const MAX_SECRET: usize = 5 * 512;

/// The target name of `name` (`Zuno/github`). An isolated dev instance (`ZUNO_ISOLATED=<tag>`)
/// gets its own entry, so it can never read or overwrite the real one.
pub fn target(name: &str) -> String {
    match std::env::var("ZUNO_ISOLATED") {
        Ok(tag) if !tag.trim().is_empty() => format!("Zuno/{}/{name}", tag.trim()),
        _ => format!("Zuno/{name}"),
    }
}

/// Stores `secret` under `target` for `user`, replacing an earlier one.
pub fn write(target: &str, user: &str, secret: &str) -> windows::core::Result<()> {
    let bytes = secret.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_SECRET {
        return Err(windows::core::Error::from(windows::Win32::Foundation::ERROR_INVALID_PARAMETER));
    }
    let target = HSTRING::from(target);
    let user = HSTRING::from(user);
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr() as *mut u16),
        UserName: PWSTR(user.as_ptr() as *mut u16),
        CredentialBlobSize: bytes.len() as u32,
        CredentialBlob: bytes.as_ptr() as *mut u8,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: the strings and the blob outlive the call, which copies them.
    unsafe { CredWriteW(&credential, 0) }
}

/// The user name and secret stored under `target`, or `None` when there is none.
pub fn read(target: &str) -> Option<(String, String)> {
    let mut found: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `found` receives a buffer this function frees with `CredFree`.
    unsafe {
        CredReadW(&HSTRING::from(target), CRED_TYPE_GENERIC, None, &mut found).ok()?;
        let credential = &*found;
        let secret = std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize);
        let user = if credential.UserName.is_null() {
            String::new()
        } else {
            credential.UserName.to_string().unwrap_or_default()
        };
        let secret = String::from_utf8(secret.to_vec()).ok();
        CredFree(found.cast());
        secret.map(|secret| (user, secret))
    }
}

/// Removes the entry; `false` when there was none.
pub fn delete(target: &str) -> bool {
    // SAFETY: plain call with a valid string.
    unsafe { CredDeleteW(&HSTRING::from(target), CRED_TYPE_GENERIC, None) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_round_trips_and_is_deleted() {
        let name = format!("Zuno/test-roundtrip-{}", std::process::id());
        assert!(read(&name).is_none());
        write(&name, "octo", "ghp_first").unwrap();
        write(&name, "octo", "ghp_second").unwrap();
        assert_eq!(read(&name), Some(("octo".to_string(), "ghp_second".to_string())));
        assert!(delete(&name));
        assert!(read(&name).is_none() && !delete(&name));
    }

    #[test]
    fn empty_and_oversized_secrets_are_refused() {
        assert!(write("Zuno/test-refused", "u", "").is_err());
        assert!(write("Zuno/test-refused", "u", &"x".repeat(MAX_SECRET + 1)).is_err());
        assert!(read("Zuno/test-refused").is_none());
    }

    #[test]
    fn targets_follow_the_isolation_tag() {
        // The environment is shared by the test threads: only read it here.
        let tagged = std::env::var("ZUNO_ISOLATED").ok().filter(|t| !t.trim().is_empty());
        match tagged {
            Some(tag) => assert_eq!(target("github"), format!("Zuno/{}/github", tag.trim())),
            None => assert_eq!(target("github"), "Zuno/github"),
        }
    }
}
