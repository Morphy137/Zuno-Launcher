//! Spike switches, read once from environment variables so every variant runs from one binary.

use std::env;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hover {
    /// Native layered window on the edge receives WM_MOUSEMOVE (default).
    HotZone,
    /// WH_MOUSE_LL hook sees every mouse move system-wide.
    LowLevelHook,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backdrop {
    None,
    Mica,
    Acrylic,
    Blur,
    Tabbed,
    /// SetWindowCompositionAttribute(ACCENT_ENABLE_ACRYLICBLURBEHIND).
    LegacyAcrylic,
}

#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub hover: Hover,
    pub backdrop: Backdrop,
    /// WebView2 TrySuspend + low memory target while hidden.
    pub mitigations: bool,
    /// SetWindowRgn click-through outside the notch.
    pub region: bool,
    pub start_shown: bool,
    /// Send WM_NCACTIVATE(TRUE) on reveal so DWM backdrops render their active look.
    pub force_active: bool,
}

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default().to_ascii_lowercase()
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            hover: match var("ZUNO_HOVER").as_str() {
                "llhook" => Hover::LowLevelHook,
                _ => Hover::HotZone,
            },
            backdrop: match var("ZUNO_BACKDROP").as_str() {
                "mica" => Backdrop::Mica,
                "acrylic" => Backdrop::Acrylic,
                "blur" => Backdrop::Blur,
                "tabbed" => Backdrop::Tabbed,
                "legacy-acrylic" => Backdrop::LegacyAcrylic,
                _ => Backdrop::None,
            },
            mitigations: var("ZUNO_MITIGATIONS") != "0",
            region: var("ZUNO_REGION") != "0",
            start_shown: var("ZUNO_START") == "shown",
            force_active: var("ZUNO_FORCE_ACTIVE") == "1",
        }
    }
}
