//! UI strings: `zuno_core::i18n::Messages` as a GPUI global. [`I18n::set_language`] swaps the
//! dictionary and redraws every window, so the language changes live.

use std::fmt::Display;

use zuno_core::i18n::{Language, Messages};
use zuno_shell::gpui::{App, Global, SharedString};

pub struct I18n {
    messages: Messages,
}

impl Global for I18n {}

impl I18n {
    pub fn new(language: Language) -> Self {
        Self { messages: Messages::new(language) }
    }

    pub fn of(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn language(&self) -> Language {
        self.messages.language
    }

    pub fn messages(&self) -> &Messages {
        &self.messages
    }

    pub fn set_language(language: Language, cx: &mut App) {
        if cx.global::<Self>().language() != language {
            cx.set_global(Self::new(language));
            cx.refresh_windows();
        }
    }

    /// Re-reads the active language's dictionary from disk in debug builds and redraws every
    /// window when any entry changed.
    #[cfg(debug_assertions)]
    pub fn reload(cx: &mut App) -> bool {
        let language = cx.global::<Self>().language();
        let fresh = Self::new(language);
        if cx.global::<Self>().messages == fresh.messages {
            return false;
        }
        cx.set_global(fresh);
        cx.refresh_windows();
        true
    }
}

/// Text for `key` in the current language.
pub fn t(cx: &App, key: &str) -> SharedString {
    SharedString::from(I18n::of(cx).messages.t(key).to_string())
}

/// [`t`] with `{name}` placeholders filled in.
pub fn t_with(cx: &App, key: &str, params: &[(&str, &dyn Display)]) -> SharedString {
    SharedString::from(I18n::of(cx).messages.t_with(key, params).into_owned())
}

/// Text for a count (`<key>.one` / `<key>.other`), with `{count}` filled in.
pub fn plural(cx: &App, key: &str, count: u64, params: &[(&str, &dyn Display)]) -> SharedString {
    SharedString::from(I18n::of(cx).messages.plural(key, count, params))
}
