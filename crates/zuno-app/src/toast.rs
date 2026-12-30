//! Windows toasts for every widget that notifies. An unpackaged app shows them under one
//! AppUserModelID registered by setup and refreshed on the first notification.

use std::{ffi::OsStr, os::windows::ffi::OsStrExt, sync::Once};

use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
    core::{HSTRING, PCWSTR, w},
};

const APP_ID: &str = "Morphy137.Zuno";

fn register() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        set_property(w!("DisplayName"), OsStr::new("Zuno"));
        // A development build must never point the installed app's icon at its build folder.
        if let Some(icon) = zuno_core::platform::installed_dir().map(|dir| dir.join("zuno.png")).filter(|p| p.is_file())
        {
            set_property(w!("IconUri"), icon.as_os_str());
        }
    });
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

fn document(title: &str, body: &str, silent: bool) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual>{}</toast>",
        escape(title),
        escape(body),
        if silent { "<audio silent=\"true\"/>" } else { "" }
    )
}

#[cfg_attr(not(any(feature = "agent-usage", feature = "game-reminders", feature = "github")), allow(dead_code))]
pub fn show(title: &str, body: &str) -> windows::core::Result<()> {
    send(&document(title, body, false))
}

/// [`show`] without the notification sound, for a caller that plays its own.
#[cfg_attr(not(feature = "focus"), allow(dead_code))]
pub fn show_silent(title: &str, body: &str) -> windows::core::Result<()> {
    send(&document(title, body, true))
}

/// [`show_silent`] in place of the last one with this `tag`.
pub fn replace(tag: &str, title: &str, body: &str) -> windows::core::Result<()> {
    deliver(&document(title, body, true), Some(tag))
}

fn send(document: &str) -> windows::core::Result<()> {
    deliver(document, None)
}

fn deliver(document: &str, tag: Option<&str>) -> windows::core::Result<()> {
    register();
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
            document("A & B", "<\"x\">", false).contains("<text>A &amp; B</text><text>&lt;&quot;x&quot;&gt;</text>")
        );
        assert!(document("A", "B", true).ends_with("<audio silent=\"true\"/></toast>"));
    }
}
