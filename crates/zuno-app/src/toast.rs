//! Windows toasts for every widget that notifies. An unpackaged app shows them under one
//! AppUserModelID registered for the user, written the first time one is sent.

use windows::{
    Data::Xml::Dom::XmlDocument,
    UI::Notifications::{ToastNotification, ToastNotificationManager},
    Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW},
    core::{HSTRING, w},
};

const APP_ID: &str = "Morphy137.Zuno";

fn register() {
    let name: Vec<u16> = "Zuno".encode_utf16().chain([0]).collect();
    // SAFETY: the data pointer and its length in bytes describe `name`, which outlives the call.
    let _ = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Classes\\AppUserModelId\\Morphy137.Zuno"),
            w!("DisplayName"),
            REG_SZ.0,
            Some(name.as_ptr().cast()),
            std::mem::size_of_val(name.as_slice()) as u32,
        )
    };
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn document(title: &str, body: &str) -> String {
    format!(
        "<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text></binding></visual></toast>",
        escape(title),
        escape(body)
    )
}

#[cfg_attr(
    not(any(feature = "agent-usage", feature = "game-reminders", feature = "github", feature = "service-status")),
    allow(dead_code)
)]
pub fn show(title: &str, body: &str) -> windows::core::Result<()> {
    register();
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(document(title, body)))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP_ID))?.Show(&toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_escaped_into_the_toast() {
        assert!(document("A & B", "<\"x\">").contains("<text>A &amp; B</text><text>&lt;&quot;x&quot;&gt;</text>"));
    }
}
