//! The Discord widget's data, UI-agnostic. Zuno never talks to Discord: it only reads the toast
//! notifications Windows shows for the Discord app ([`source`]), turns each into a [`Notice`]
//! ([`parse`]) and keeps them in memory for a while ([`Inbox`]). Nothing is ever sent, and nothing
//! is written to disk.

#[cfg(windows)]
pub mod capture;
pub mod icons;
pub mod source;

use std::collections::HashSet;

use crate::widgets::discord::DiscordSettings;

/// Where a message was written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// A direct message.
    Direct,
    /// A group chat, by its name.
    Group(String),
    /// A channel of a server (`server` is empty when the toast does not say).
    Channel { server: String, channel: String },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mention {
    #[default]
    None,
    /// `@you` (or a role: the toast text cannot tell them apart).
    User,
    /// `@everyone` or `@here`.
    Everyone,
}

/// One Windows notification of Discord.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// Windows' id of the notification (unique together with `at`).
    pub id: u32,
    /// When Windows received it, in Unix seconds.
    pub at: i64,
    pub who: String,
    pub text: String,
    pub place: Place,
    pub mention: Mention,
    /// The message carries an image or a file and has no text of its own.
    pub image: bool,
}

/// Phrases of Discord's own text for a message without text, in the languages Zuno is translated to.
const IMAGE_LINES: [&str; 8] = [
    "sent an image",
    "sent an attachment",
    "sent a file",
    "sent a gif",
    "sent a photo",
    "envió una imagen",
    "envió un archivo",
    "envió un adjunto",
];

/// Reads a toast: its first text is the title (`Lena`, `Lena (Friends)` for a group chat or
/// `Marco (#dev, Zuno dev)` for a channel) and the rest is the message. `None` for a toast without
/// a title, which is not a message.
pub fn parse(id: u32, at: i64, title: &str, body: &str) -> Option<Notice> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let (who, place) = match title.strip_suffix(')').and_then(|t| t.rsplit_once(" (")) {
        Some((who, inner)) if !who.trim().is_empty() => match inner.strip_prefix('#') {
            Some(rest) => {
                let (channel, server) = rest.split_once(", ").unwrap_or((rest, ""));
                (who, Place::Channel { server: server.trim().to_string(), channel: channel.trim().to_string() })
            }
            None => (who, Place::Group(inner.trim().to_string())),
        },
        _ => (title, Place::Direct),
    };
    let text = body.trim();
    let lower = text.to_lowercase();
    let image = text.is_empty() || IMAGE_LINES.iter().any(|line| lower == *line);
    let mention = match place {
        Place::Channel { .. } => mention_of(&lower),
        _ => Mention::None,
    };
    Some(Notice {
        id,
        at,
        who: who.trim().to_string(),
        text: if image { String::new() } else { text.to_string() },
        place,
        mention,
        image,
    })
}

fn mention_of(lower: &str) -> Mention {
    if lower.contains("@everyone") || lower.contains("@here") {
        return Mention::Everyone;
    }
    let at_name =
        lower.match_indices('@').any(|(i, _)| lower[i + 1..].chars().next().is_some_and(char::is_alphanumeric));
    if at_name { Mention::User } else { Mention::None }
}

/// One of the messages of a [`Thread`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    /// Windows' id of its notification (unique together with `at`).
    pub id: u32,
    pub text: String,
    pub image: bool,
    pub mention: Mention,
    pub at: i64,
}

/// A person's messages in one place, oldest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thread {
    pub who: String,
    pub place: Place,
    pub favourite: bool,
    pub messages: Vec<Message>,
    /// The newest message's time.
    pub latest: i64,
}

impl Thread {
    pub fn mentioned(&self) -> bool {
        self.messages.iter().any(|m| m.mention != Mention::None)
    }
}

/// Most notices kept; Windows itself keeps about twenty per app.
const CAPACITY: usize = 200;

/// The notices of the last while, kept in memory only.
#[derive(Clone, Debug, Default)]
pub struct Inbox {
    notices: Vec<Notice>,
    /// `(id, at)` of the notices marked as seen, for as long as Zuno or Windows holds them.
    seen: HashSet<(u32, i64)>,
}

impl Inbox {
    /// Adds what Windows shows now; a notice that left Windows' list stays until it is too old.
    /// One already older than `keep_secs` is left out. True when the inbox changed.
    pub fn ingest(&mut self, current: Vec<Notice>, now: i64, keep_secs: i64) -> bool {
        if !self.seen.is_empty() {
            let held: HashSet<_> = current.iter().chain(&self.notices).map(|n| (n.id, n.at)).collect();
            self.seen.retain(|key| held.contains(key));
        }
        let mut changed = false;
        for notice in current {
            if now - notice.at <= keep_secs && !self.notices.iter().any(|n| n.id == notice.id && n.at == notice.at) {
                self.notices.push(notice);
                changed = true;
            }
        }
        if changed {
            self.notices.sort_by_key(|n| n.at);
            let extra = self.notices.len().saturating_sub(CAPACITY);
            self.notices.drain(..extra);
        }
        changed
    }

    /// Forgets notices older than `keep_secs`. True when any went.
    pub fn prune(&mut self, now: i64, keep_secs: i64) -> bool {
        let before = self.notices.len();
        self.notices.retain(|n| now - n.at <= keep_secs);
        self.notices.len() != before
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Hides what the conversation with `who` in `place` shows now; its next message brings it
    /// back. True when something was hidden.
    pub fn mark_seen(&mut self, who: &str, place: &Place, settings: &DiscordSettings) -> bool {
        self.see(|n| n.who.eq_ignore_ascii_case(who) && n.place == *place && settings.allows(n))
    }

    /// [`Self::mark_seen`] for every conversation shown.
    pub fn mark_all_seen(&mut self, settings: &DiscordSettings) -> bool {
        self.see(|n| settings.allows(n))
    }

    fn see(&mut self, shown: impl Fn(&Notice) -> bool) -> bool {
        let before = self.seen.len();
        self.seen.extend(self.notices.iter().filter(|n| shown(n)).map(|n| (n.id, n.at)));
        self.seen.len() != before
    }

    pub fn is_empty(&self) -> bool {
        self.notices.is_empty()
    }

    /// The servers and channels seen, for the settings list (`(server, channels)`, first seen first).
    pub fn servers(&self) -> Vec<(String, Vec<String>)> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for notice in &self.notices {
            let Place::Channel { server, channel } = &notice.place else { continue };
            if server.is_empty() {
                continue;
            }
            let at = match out.iter().position(|(s, _)| s == server) {
                Some(at) => at,
                None => {
                    out.push((server.clone(), Vec::new()));
                    out.len() - 1
                }
            };
            if !out[at].1.contains(channel) {
                out[at].1.push(channel.clone());
            }
        }
        out
    }

    /// People seen, newest first (the settings' "Add favourite" suggestions).
    pub fn people(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for notice in self.notices.iter().rev() {
            if !out.iter().any(|w| w.eq_ignore_ascii_case(&notice.who)) {
                out.push(notice.who.clone());
            }
        }
        out
    }

    /// What the surfaces show: the notices that pass the settings and are not too old, grouped by
    /// person and place; favourites first, then the most recent.
    pub fn threads(&self, settings: &DiscordSettings, now: i64) -> Vec<Thread> {
        let keep = settings.keep.seconds();
        let mut threads: Vec<Thread> = Vec::new();
        let unseen = |n: &&Notice| !self.seen.contains(&(n.id, n.at));
        for notice in self.notices.iter().filter(|n| now - n.at <= keep && settings.allows(n)).filter(unseen) {
            let message = Message {
                id: notice.id,
                text: notice.text.clone(),
                image: notice.image,
                mention: notice.mention,
                at: notice.at,
            };
            match threads.iter_mut().find(|t| t.who.eq_ignore_ascii_case(&notice.who) && t.place == notice.place) {
                Some(thread) => {
                    thread.latest = thread.latest.max(notice.at);
                    thread.messages.push(message);
                }
                None => threads.push(Thread {
                    who: notice.who.clone(),
                    place: notice.place.clone(),
                    favourite: settings.is_favourite(&notice.who),
                    latest: notice.at,
                    messages: vec![message],
                }),
            }
        }
        threads.sort_by(|a, b| b.favourite.cmp(&a.favourite).then(b.latest.cmp(&a.latest)));
        threads
    }
}

/// Palette of the initials circles, picked by name.
const AVATARS: [u32; 8] = [0xF8A21A, 0x5865F2, 0x2F6BEB, 0x14B8A6, 0x9B59B6, 0x3BA55C, 0xEB459E, 0xF47B67];
/// Palette of the server tiles.
const SERVERS: [u32; 6] = [0xDB2777, 0x16A34A, 0x2F6BEB, 0x7C3AED, 0x0D9488, 0xF59E0B];

fn hash(name: &str) -> usize {
    // FNV-1a over the lower-cased name: the same colour on every run and every surface.
    let mut h: u32 = 0x811C_9DC5;
    for b in name.trim().to_lowercase().bytes() {
        h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
    }
    h as usize
}

/// `0xRRGGBB` of a person's circle.
pub fn avatar_color(who: &str) -> u32 {
    AVATARS[hash(who) % AVATARS.len()]
}

/// `0xRRGGBB` of a server's tile.
pub fn server_color(server: &str) -> u32 {
    SERVERS[(hash(server) >> 5) % SERVERS.len()]
}

/// The first letter, upper case.
pub fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "?".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::discord::Keep;

    fn notice(id: u32, at: i64, who: &str, text: &str) -> Notice {
        parse(id, at, who, text).unwrap()
    }

    #[test]
    fn titles_tell_direct_group_and_channel_messages_apart() {
        assert_eq!(notice(1, 0, "Lena", "hi").place, Place::Direct);
        assert_eq!(notice(1, 0, "Lena (Friends)", "hi").place, Place::Group("Friends".into()));
        let n = notice(1, 0, "Marco (#dev, Zuno dev)", "hi");
        assert_eq!(n.who, "Marco");
        assert_eq!(n.place, Place::Channel { server: "Zuno dev".into(), channel: "dev".into() });
        // A channel without a server name.
        assert_eq!(
            notice(1, 0, "Marco (#dev)", "hi").place,
            Place::Channel { server: String::new(), channel: "dev".into() }
        );
        assert!(parse(1, 0, "  ", "hi").is_none());
    }

    #[test]
    fn mentions_and_images_are_found_in_the_text() {
        let channel = |text: &str| notice(1, 0, "Marco (#dev, Zuno dev)", text);
        assert_eq!(channel("@you the PR is ready").mention, Mention::User);
        assert_eq!(channel("hey @everyone, build is out").mention, Mention::Everyone);
        assert_eq!(channel("@here standup").mention, Mention::Everyone);
        assert_eq!(channel("mail me at a@ b").mention, Mention::None);
        assert_eq!(channel("plain message").mention, Mention::None);
        // A direct message never counts as a mention.
        assert_eq!(notice(1, 0, "Lena", "@you hi").mention, Mention::None);
        let image = notice(1, 0, "Sofi", "Sent an image");
        assert!(image.image && image.text.is_empty());
        assert!(notice(1, 0, "Sofi", "").image);
        assert!(!notice(1, 0, "Sofi", "an image of a cat").image);
    }

    #[test]
    fn the_inbox_keeps_notices_after_windows_drops_them_until_they_age_out() {
        let mut inbox = Inbox::default();
        let keep = Keep::Quarter.seconds();
        assert!(inbox.ingest(vec![notice(1, 100, "Lena", "a"), notice(2, 200, "Lena", "b")], 200, keep));
        // The same toasts again change nothing; a new one does.
        assert!(!inbox.ingest(vec![notice(1, 100, "Lena", "a")], 210, keep));
        assert!(inbox.ingest(vec![notice(3, 300, "Kai", "c")], 300, keep));
        let settings = DiscordSettings { keep: Keep::Quarter, ..Default::default() };
        assert_eq!(inbox.threads(&settings, 400).len(), 2);
        assert!(inbox.threads(&settings, 100 + 900 + 1).iter().all(|t| t.who == "Kai" || t.messages.len() == 1));
        assert!(inbox.prune(300 + 901, keep));
        assert!(inbox.is_empty());
        // Windows still lists it: it does not come back, and reading it again changes nothing.
        assert!(!inbox.ingest(vec![notice(3, 300, "Kai", "c")], 300 + 902, keep));
        assert!(inbox.is_empty());
    }

    #[test]
    fn seen_conversations_hide_until_their_next_message() {
        let settings = DiscordSettings::default();
        let (now, keep) = (100, settings.keep.seconds());
        let toasts =
            || vec![notice(1, 10, "Lena", "a"), notice(2, 20, "Lena (Friends)", "b"), notice(3, 30, "Kai", "c")];
        let mut inbox = Inbox::default();
        inbox.ingest(toasts(), now, keep);
        let who = |inbox: &Inbox| inbox.threads(&settings, now).into_iter().map(|t| t.who).collect::<Vec<_>>();

        assert!(inbox.mark_seen("lena", &Place::Direct, &settings));
        assert!(!inbox.mark_seen("lena", &Place::Direct, &settings), "nothing left to hide");
        assert_eq!(who(&inbox), ["Kai", "Lena"], "her group message is another conversation");
        // Windows still lists the toasts: they stay seen.
        assert!(!inbox.ingest(toasts(), now, keep));
        assert_eq!(who(&inbox), ["Kai", "Lena"]);
        // A new message brings the conversation back with only what is new.
        assert!(inbox.ingest(vec![notice(4, 40, "Lena", "d")], now, keep));
        let threads = inbox.threads(&settings, now);
        assert_eq!((threads.len(), threads[0].messages.len(), threads[0].messages[0].id), (3, 1, 4));

        assert!(inbox.mark_all_seen(&settings));
        assert!(who(&inbox).is_empty());
        assert_eq!(inbox.people().len(), 2, "the settings still know the people");
    }

    #[test]
    fn a_shorter_keep_time_does_not_bring_seen_messages_back() {
        let mut settings = DiscordSettings { keep: Keep::Quarter, ..Default::default() };
        let toast = || vec![notice(1, 0, "Lena", "a")];
        let mut inbox = Inbox::default();
        inbox.ingest(toast(), 10, settings.keep.seconds());
        inbox.mark_all_seen(&settings);
        inbox.prune(1000, settings.keep.seconds());
        inbox.ingest(toast(), 1000, settings.keep.seconds());
        settings.keep = Keep::Hour;
        inbox.ingest(toast(), 1000, settings.keep.seconds());
        assert!(inbox.threads(&settings, 1000).is_empty());
        // Gone from Windows' list and from the inbox: nothing left to remember.
        inbox.prune(9000, settings.keep.seconds());
        inbox.ingest(Vec::new(), 9000, settings.keep.seconds());
        assert!(inbox.seen.is_empty());
    }

    #[test]
    fn threads_group_by_person_and_put_favourites_first() {
        let mut inbox = Inbox::default();
        let toasts = vec![
            notice(1, 10, "Lena", "a"),
            notice(2, 20, "Kai", "b"),
            notice(3, 30, "lena", "c"),
            notice(4, 40, "Marco (#dev, Zuno dev)", "@you d"),
        ];
        inbox.ingest(toasts, 50, Keep::Hour.seconds());
        let mut settings = DiscordSettings::default();
        let threads = inbox.threads(&settings, 50);
        let names: Vec<_> = threads.iter().map(|t| t.who.as_str()).collect();
        assert_eq!(names, ["Marco", "Lena", "Kai"]);
        assert_eq!(threads[1].messages.len(), 2);
        assert!(threads[0].mentioned());
        settings.add_favourite("Kai");
        assert_eq!(inbox.threads(&settings, 50)[0].who, "Kai");
        // Too old for the keep time: gone.
        assert!(inbox.threads(&settings, 50 + Keep::Hour.seconds()).is_empty());
    }

    #[test]
    fn servers_and_people_are_listed_for_the_settings() {
        let mut inbox = Inbox::default();
        let toasts = vec![
            notice(1, 10, "Marco (#dev, Zuno dev)", "a"),
            notice(2, 20, "Ana (#releases, Zuno dev)", "b"),
            notice(3, 30, "Kai", "c"),
        ];
        inbox.ingest(toasts, 50, Keep::Hour.seconds());
        assert_eq!(inbox.servers(), vec![("Zuno dev".to_string(), vec!["dev".to_string(), "releases".to_string()])]);
        assert_eq!(inbox.people(), ["Kai", "Ana", "Marco"]);
    }

    #[test]
    fn colours_are_stable_per_name() {
        assert_eq!(avatar_color("Lena"), avatar_color(" lena "));
        assert_eq!(initial(" marco"), "M");
        assert_eq!(initial("  "), "?");
    }
}
