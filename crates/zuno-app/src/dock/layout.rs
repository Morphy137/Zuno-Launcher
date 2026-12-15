//! The dock row (P10 + L2) laid out in CSS px of the Tauri dock, so the shape is known before
//! anything paints (no measuring pass, no one-frame lag on reveal): left cluster (Open Zuno +
//! section dots), engraved divider, app slots, divider, then the wells. Every well has a fixed
//! width (per its settings, never per what it shows: its text truncates), so a ticking countdown
//! or a new track never moves the others; only the number of wells grows the row. Pure.

use zuno_core::tokens::sizes::{WELL_GAP, WELL_PAD_COMPACT, WELL_PAD_X};

/// Row padding at both ends and gap between its parts.
pub const PAD: f32 = 10.0;
pub const GAP: f32 = 5.0;
/// Open Zuno (32) + gap (6) + dots (10) + right padding (2).
pub const DOTS_W: f32 = 10.0;
pub const OPEN: f32 = 32.0;
pub const DOTS_X: f32 = OPEN + 6.0;
pub const LEFT: f32 = DOTS_X + DOTS_W + 2.0;
pub const DIVIDER: f32 = 2.0;
pub const SLOT_W: f32 = 38.0;
pub const SLOT_H: f32 = 40.0;
pub const SLOT_GAP: f32 = 6.0;
/// Left edge and text column of the Running sets well.
pub const RUNNING_TEXT_X: f32 = WELL_PAD_X + 22.0 + WELL_GAP;
pub const RUNNING_TEXT: f32 = 90.0;
/// Countdown column of the Focus well: `0:00:00` in tabular digits.
pub const FOCUS_TIME: f32 = 40.0;
/// Width of a media button slot.
pub const CONTROL: f32 = 21.0;
pub const ART: f32 = 26.0;
/// Gap and text column of the media well.
pub const MEDIA_GAP: f32 = WELL_GAP;
pub const MEDIA_TEXT: f32 = 98.0;
/// Room between the text and the first button slot, and after the last one.
pub const CONTROLS_LEAD: f32 = 4.0;
pub const CONTROLS_TRAIL: f32 = 4.0;
/// The Zuno actions well: bare icons.
pub const ACTION_PAD: f32 = WELL_PAD_X;
pub const ACTION_ICON: f32 = 18.0;
pub const ACTION_GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    Left,
    Divider,
    Apps,
    WellsDivider,
    Focus,
    Renewal,
    Running,
    Usage,
    OpenApps,
    Discord,
    Games,
    Agents,
    Github,
    Status,
    Media,
    Actions,
}

/// What the row holds: which wells show and their fixed widths.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Content {
    /// App slots in the active section (0 shows the `+` slot).
    pub apps: usize,
    /// Width of the whole Subscriptions well.
    pub renewal: Option<f32>,
    pub running: bool,
    pub focus: bool,
    /// Width of the whole Agent usage well.
    pub usage: Option<f32>,
    /// Width of the Open apps well.
    pub open_apps: Option<f32>,
    /// Width of the Discord well.
    pub discord: Option<f32>,
    /// Width of the Game reminders well.
    pub games: Option<f32>,
    /// Width of the Agents well.
    pub agents: Option<f32>,
    /// Width of the GitHub well.
    pub github: Option<f32>,
    /// Width of the Service status well.
    pub status: Option<f32>,
    pub media: Option<Media>,
    /// Keys in the Zuno actions well.
    pub actions: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Media {
    /// The well shows the track's title and artist.
    pub text: bool,
    pub buttons: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub kind: PartKind,
    /// From the row's left edge.
    pub x: f32,
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub parts: Vec<Part>,
    pub width: f32,
}

pub const RUNNING_W: f32 = RUNNING_TEXT_X + RUNNING_TEXT + WELL_PAD_X;

/// The track column (artwork, gap, text) of the media well.
pub fn media_info_width(media: &Media) -> f32 {
    ART + if media.text { MEDIA_GAP + MEDIA_TEXT } else { 0.0 }
}

pub fn media_width(media: &Media) -> f32 {
    let end = match media.buttons {
        0 if media.text => WELL_PAD_X,
        0 => 4.0,
        n => CONTROLS_LEAD + n as f32 * CONTROL + CONTROLS_TRAIL,
    };
    4.0 + media_info_width(media) + end
}

/// Left edge of the icon of well key `i`, from the well's left edge.
pub fn actions_icon_x(i: usize) -> f32 {
    ACTION_PAD + i as f32 * (ACTION_ICON + ACTION_GAP)
}

pub fn actions_width(keys: usize) -> f32 {
    actions_icon_x(keys.max(1) - 1) + ACTION_ICON + ACTION_PAD
}

pub fn apps_width(apps: usize) -> f32 {
    let n = apps.max(1) as f32;
    n * SLOT_W + (n - 1.0) * SLOT_GAP
}

/// Left edge of the Focus countdown, after the sky picture.
pub const FOCUS_TIME_X: f32 = WELL_PAD_COMPACT + 24.0 + WELL_GAP;
/// Sky picture, countdown, pause and stop.
pub const FOCUS_W: f32 = FOCUS_TIME_X + FOCUS_TIME + WELL_GAP + 14.0 + WELL_GAP + 12.0 + WELL_PAD_X;

pub fn row(content: &Content) -> Row {
    let mut parts = Vec::new();
    let mut x = PAD;
    let mut push = |kind: PartKind, width: f32| {
        if !parts.is_empty() {
            x += GAP;
        }
        parts.push(Part { kind, x, width });
        x += width;
    };
    push(PartKind::Left, LEFT);
    push(PartKind::Divider, DIVIDER);
    push(PartKind::Apps, apps_width(content.apps));
    let wells = [
        content.renewal,
        content.running.then_some(RUNNING_W),
        content.focus.then_some(FOCUS_W),
        content.usage,
        content.open_apps,
        content.discord,
        content.games,
        content.agents,
        content.github,
        content.status,
    ];
    if wells.iter().any(Option::is_some) || content.media.is_some() || content.actions.is_some() {
        push(PartKind::WellsDivider, DIVIDER);
    }
    if let Some(width) = content.renewal {
        push(PartKind::Renewal, width);
    }
    if content.running {
        push(PartKind::Running, RUNNING_W);
    }
    if content.focus {
        push(PartKind::Focus, FOCUS_W);
    }
    if let Some(width) = content.usage {
        push(PartKind::Usage, width);
    }
    if let Some(width) = content.open_apps {
        push(PartKind::OpenApps, width);
    }
    if let Some(width) = content.discord {
        push(PartKind::Discord, width);
    }
    if let Some(width) = content.games {
        push(PartKind::Games, width);
    }
    if let Some(width) = content.agents {
        push(PartKind::Agents, width);
    }
    if let Some(width) = content.github {
        push(PartKind::Github, width);
    }
    if let Some(width) = content.status {
        push(PartKind::Status, width);
    }
    if let Some(media) = &content.media {
        push(PartKind::Media, media_width(media));
    }
    if let Some(keys) = content.actions {
        push(PartKind::Actions, actions_width(keys));
    }
    Row { width: x + PAD, parts }
}

impl Row {
    pub fn part(&self, kind: PartKind) -> Option<Part> {
        self.parts.iter().copied().find(|p| p.kind == kind)
    }

    /// Centre of app slot `i`, from the row's left edge.
    pub fn slot_center(&self, i: usize) -> f32 {
        self.part(PartKind::Apps).map_or(0.0, |p| p.x + i as f32 * (SLOT_W + SLOT_GAP) + SLOT_W / 2.0)
    }
}

/// `width` rounded up to an even number of device pixels, so the centred shape sits on whole
/// pixels at any scale.
pub fn even_width(width: f32, dpr: f32) -> f32 {
    ((width * dpr / 2.0).ceil() * 2.0) / dpr
}

/// `v` rounded to whole device pixels.
pub fn snap(v: f32, dpr: f32) -> f32 {
    (v * dpr).round() / dpr
}

/// Centred left edge of a shape `width` wide in a window `window` wide.
pub fn centred_left(window: f32, width: f32, dpr: f32) -> f32 {
    snap((window - width) / 2.0, dpr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_only_row_matches_the_tauri_dock() {
        let row = row(&Content { apps: 6, ..Content::default() });
        // 10 + 50 + 5 + 2 + 5 + (6 × 38 + 5 × 6) + 10
        assert_eq!(row.width, 10.0 + LEFT + 5.0 + 2.0 + 5.0 + 258.0 + 10.0);
        assert_eq!(row.parts.len(), 3);
        assert_eq!(row.slot_center(0), 10.0 + LEFT + 5.0 + 2.0 + 5.0 + 19.0);
    }

    #[test]
    fn empty_section_keeps_one_slot() {
        assert_eq!(apps_width(0), SLOT_W);
        assert_eq!(apps_width(0), apps_width(1));
    }

    #[test]
    fn wells_follow_a_second_divider_with_fixed_widths() {
        let media = Some(Media { text: true, buttons: 3 });
        let content = Content { apps: 2, renewal: Some(91.0), media, ..Content::default() };
        let row = row(&content);
        let kinds: Vec<_> = row.parts.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                PartKind::Left,
                PartKind::Divider,
                PartKind::Apps,
                PartKind::WellsDivider,
                PartKind::Renewal,
                PartKind::Media
            ]
        );
        assert_eq!(row.part(PartKind::Renewal).unwrap().width, 91.0);
        assert_eq!(
            row.part(PartKind::Media).unwrap().width,
            4.0 + 26.0 + WELL_GAP + MEDIA_TEXT + CONTROLS_LEAD + 63.0 + CONTROLS_TRAIL
        );
        assert_eq!(row.part(PartKind::Media).unwrap().width, 206.0);
        let last = row.parts.last().unwrap();
        assert_eq!(row.width, last.x + last.width + PAD);
    }

    #[test]
    fn the_actions_well_is_bare_icons_with_even_gaps() {
        assert_eq!(actions_width(4), WELL_PAD_X + 4.0 * 18.0 + 3.0 * 10.0 + WELL_PAD_X);
        assert_eq!(actions_width(4), 118.0);
        assert_eq!(actions_width(6), 174.0);
        let row = row(&Content { apps: 1, actions: Some(4), ..Content::default() });
        assert!(row.part(PartKind::WellsDivider).is_some());
        assert_eq!(row.parts.last().map(|p| p.kind), Some(PartKind::Actions));
    }

    #[test]
    fn content_never_changes_a_well_width() {
        let a = row(&Content { apps: 3, running: true, focus: true, ..Content::default() });
        let b = row(&Content { apps: 3, running: true, focus: true, ..Content::default() });
        assert_eq!(a, b);
        assert_eq!(a.part(PartKind::Focus).unwrap().width, 126.0);
        assert_eq!(a.part(PartKind::Running).unwrap().width, 135.0);
    }

    #[test]
    fn even_device_widths() {
        assert_eq!(even_width(101.0, 1.0), 102.0);
        assert_eq!(even_width(100.2, 1.25), 100.8);
        assert_eq!(centred_left(1920.0, 400.0, 1.0), 760.0);
    }
}
