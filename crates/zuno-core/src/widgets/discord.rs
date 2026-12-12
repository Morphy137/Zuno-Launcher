//! Settings of the Discord widget, as stored in the config. Always compiled, so a build without
//! the `discord` feature keeps the entry untouched; the notices themselves live in
//! [`crate::discord`].

use serde::{Deserialize, Serialize};

use crate::discord::{Mention, Notice, Place};

/// How long notices stay in the widget after Discord shows them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Keep {
    Quarter,
    #[default]
    Hour,
    FourHours,
    Day,
}

impl Keep {
    pub const ALL: [Keep; 4] = [Keep::Quarter, Keep::Hour, Keep::FourHours, Keep::Day];

    pub fn seconds(self) -> i64 {
        match self {
            Keep::Quarter => 15 * 60,
            Keep::Hour => 60 * 60,
            Keep::FourHours => 4 * 60 * 60,
            Keep::Day => 24 * 60 * 60,
        }
    }
}

/// A server Zuno has seen a notification from, and whether its plain messages show.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    #[serde(default = "yes")]
    pub on: bool,
}

fn yes() -> bool {
    true
}

/// Most servers kept in the list.
pub const MAX_SERVERS: usize = 40;
/// Most favourite people.
pub const MAX_FAVOURITES: usize = 24;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiscordSettings {
    /// Direct messages, and group chats with `group_dms`.
    pub direct: bool,
    pub group_dms: bool,
    /// Messages that mention the user; `everyone` adds `@everyone` and `@here`.
    pub mentions: bool,
    pub everyone: bool,
    /// Plain messages of servers, every one or (`only_chosen`) the servers switched on.
    pub server_messages: bool,
    pub only_chosen: bool,
    /// Messages that carry an image or a file show as a "sent an image" line.
    pub images: bool,
    pub servers: Vec<Server>,
    /// Shown first, even when others are newer.
    pub favourites: Vec<String>,
    pub keep: Keep,
    pub show_text: bool,
    /// The count on the dock icon and the rail tile.
    pub badge: bool,
    pub blur_until_hover: bool,
    pub hide_while_sharing: bool,
    pub hide_in_focus: bool,
}

impl Default for DiscordSettings {
    fn default() -> Self {
        Self {
            direct: true,
            group_dms: true,
            mentions: true,
            everyone: false,
            server_messages: false,
            only_chosen: false,
            images: true,
            servers: Vec::new(),
            favourites: Vec::new(),
            keep: Keep::default(),
            show_text: true,
            badge: true,
            blur_until_hover: false,
            hide_while_sharing: true,
            hide_in_focus: true,
        }
    }
}

fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl DiscordSettings {
    /// Whether a notice passes the "What to show" rules.
    pub fn allows(&self, notice: &Notice) -> bool {
        if notice.image && !self.images {
            return false;
        }
        match &notice.place {
            Place::Direct => self.direct,
            Place::Group(_) => self.direct && self.group_dms,
            Place::Channel { server, .. } => match notice.mention {
                Mention::Everyone => self.mentions && self.everyone,
                Mention::User => self.mentions,
                Mention::None => self.server_messages && (!self.only_chosen || self.server_on(server)),
            },
        }
    }

    pub fn server_on(&self, name: &str) -> bool {
        self.servers.iter().find(|s| same(&s.name, name)).is_some_and(|s| s.on)
    }

    /// Adds a server seen for the first time (switched on). False when it is known or the list is full.
    pub fn remember_server(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || self.servers.len() >= MAX_SERVERS || self.servers.iter().any(|s| same(&s.name, name)) {
            return false;
        }
        self.servers.push(Server { name: name.to_string(), on: true });
        true
    }

    pub fn is_favourite(&self, who: &str) -> bool {
        self.favourites.iter().any(|f| same(f, who))
    }

    /// Adds a favourite person. False when it is empty, known or the list is full.
    pub fn add_favourite(&mut self, who: &str) -> bool {
        let who = who.trim();
        if who.is_empty() || self.favourites.len() >= MAX_FAVOURITES || self.is_favourite(who) {
            return false;
        }
        self.favourites.push(who.to_string());
        true
    }

    pub fn remove_favourite(&mut self, who: &str) {
        self.favourites.retain(|f| !same(f, who));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(server: &str, mention: Mention) -> Notice {
        Notice {
            id: 1,
            at: 0,
            who: "Marco".into(),
            text: "hi".into(),
            place: Place::Channel { server: server.into(), channel: "dev".into() },
            mention,
            image: false,
        }
    }

    #[test]
    fn defaults_show_dms_and_mentions_only() {
        let s = DiscordSettings::default();
        assert!(s.allows(&Notice { place: Place::Direct, ..channel("Zuno dev", Mention::None) }));
        assert!(s.allows(&channel("Zuno dev", Mention::User)));
        assert!(!s.allows(&channel("Zuno dev", Mention::Everyone)));
        assert!(!s.allows(&channel("Zuno dev", Mention::None)));
    }

    #[test]
    fn server_messages_follow_the_chosen_servers() {
        let mut s = DiscordSettings { server_messages: true, only_chosen: true, ..Default::default() };
        assert!(s.remember_server("Zuno dev"));
        assert!(!s.remember_server("zuno DEV"));
        assert!(s.remember_server("Art club"));
        s.servers[1].on = false;
        assert!(s.allows(&channel("zuno dev", Mention::None)));
        assert!(!s.allows(&channel("Art club", Mention::None)));
        assert!(!s.allows(&channel("Unknown", Mention::None)));
        s.only_chosen = false;
        assert!(s.allows(&channel("Unknown", Mention::None)));
    }

    #[test]
    fn images_and_groups_have_their_own_switches() {
        let mut s = DiscordSettings::default();
        let image = Notice { image: true, place: Place::Group("Friends".into()), ..channel("", Mention::None) };
        assert!(s.allows(&image));
        s.images = false;
        assert!(!s.allows(&image));
        s.images = true;
        s.group_dms = false;
        assert!(!s.allows(&image));
    }

    #[test]
    fn favourites_ignore_case_and_repeats() {
        let mut s = DiscordSettings::default();
        assert!(s.add_favourite(" Lena "));
        assert!(!s.add_favourite("lena"));
        assert!(!s.add_favourite("  "));
        assert!(s.is_favourite("LENA"));
        s.remove_favourite("lena");
        assert!(s.favourites.is_empty());
    }

    #[test]
    fn a_bare_entry_reads_with_defaults() {
        let s: DiscordSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, DiscordSettings::default());
    }
}
