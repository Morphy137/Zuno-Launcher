//! Windows toasts for every widget that notifies. An unpackaged app shows them under one
//! AppUserModelID registered by setup and refreshed on the first notification.

use std::{ffi::OsStr, os::windows::ffi::OsStrExt, sync::OnceLock};

use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
    core::{HSTRING, PCWSTR, w},
};

const APP_ID: &str = "Morphy137.Zuno";

fn register() -> Option<&'static str> {
    static LOGO: OnceLock<Option<String>> = OnceLock::new();
    LOGO.get_or_init(|| {
        set_property(w!("DisplayName"), OsStr::new("Zuno"));
        // A development build must never point the installed app's icon at its build folder.
        let icon = zuno_core::platform::installed_dir()?.join("zuno.png");
        if !icon.is_file() {
            return None;
        }
        set_property(w!("IconUri"), icon.as_os_str());
        url::Url::from_file_path(icon).ok().map(Into::into)
    })
    .as_deref()
}

fn set_property(key: PCWSTR, value: &OsStr) {
    let data: Vec<u16> = value.encode_wide().chain([0]).collect();
    // SAFETY: the null-terminated data and property name live through the call.
    let _ = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Classes\\AppUserModelId\\Morphy137.Zuno"),
            key,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            std::mem::size_of_val(data.as_slice()) as u32,
        )
    };
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn document(title: &str, body: &str, silent: bool, logo: Option<&str>) -> String {
    let image =
        logo.map(|uri| format!(r#"<image placement="appLogoOverride" src="{}"/>"#, escape(uri))).unwrap_or_default();
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{image}</binding></visual>{}</toast>",
        escape(title),
        escape(body),
        if silent { "<audio silent=\"true\"/>" } else { "" }
    )
}

#[cfg_attr(not(any(feature = "agent-usage", feature = "game-reminders", feature = "github")), allow(dead_code))]
pub fn show(title: &str, body: &str) -> windows::core::Result<()> {
    deliver(title, body, false, None)
}

/// [`show`] without the notification sound, for a caller that plays its own.
#[cfg_attr(not(feature = "focus"), allow(dead_code))]
pub fn show_silent(title: &str, body: &str) -> windows::core::Result<()> {
    deliver(title, body, true, None)
}

/// [`show_silent`] in place of the last one with this `tag`.
pub fn replace(tag: &str, title: &str, body: &str) -> windows::core::Result<()> {
    deliver(title, body, true, Some(tag))
}

fn deliver(title: &str, body: &str, silent: bool, tag: Option<&str>) -> windows::core::Result<()> {
    let document = document(title, body, silent, register());
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(document))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    if let Some(tag) = tag {
        toast.SetTag(&HSTRING::from(tag))?;
    }
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped_into_the_toast() {
        assert!(
            document("A & B", "<\"x\">", false, None)
                .contains("<text>A &amp; B</text><text>&lt;&quot;x&quot;&gt;</text>")
        );
        assert!(document("A", "B", true, None).ends_with("<audio silent=\"true\"/></toast>"));
        assert!(!document("A", "B", false, None).contains("<image"));
    }

    #[test]
    fn logo_uses_an_escaped_local_uri_for_both_sound_modes() {
        let logo = url::Url::from_file_path(r"C:\Zuno & café #1\zuno.png").unwrap();
        for silent in [true, false] {
            let xml = document("A", "B", silent, Some(logo.as_str()));
            assert!(xml.contains(
                r#"<image placement="appLogoOverride" src="file:///C:/Zuno%20&amp;%20caf%C3%A9%20%231/zuno.png"/>"#
            ));
            assert_eq!(xml.contains("<audio"), silent);
        }
    }
}
