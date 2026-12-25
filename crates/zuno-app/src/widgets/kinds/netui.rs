//! Drawing pieces the surfaces of the GitHub widget share: the theme at a surface's scale,
//! brand marks, status colours, rings and bars, and the cards and controls of their settings pages.
//! The designs are drawn for Frost: text, tracks and surfaces come from the theme, the status
//! colours are the widgets' own.

// Each of the two widgets uses only part of it.

use std::{rc::Rc, time::Instant};

use gpui_base::input::InputEvent;
use zuno_core::tokens::Shadow;
use zuno_shell::gpui::{
    self, AnyElement, App, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement as _, IntoElement, LineCap,
    MouseButton, ParentElement as _, PathBuilder, PathStyle, Pixels, Point, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, StrokeOptions, Styled as _, Subscription, Transformation, Window, canvas, div,
    point, prelude::FluentBuilder as _, px, radians, rgb, svg,
};
use zuno_ui::{
    InputState, Theme,
    actions::{Activate, CONTEXT, ShowContextMenu},
    components::{Dropdown, SearchInput, Toggle},
    marker::Lit,
    motion::{Transition, animate, child_id, rows, swap},
    style::{Feedback as _, Numeric as _, focus_handle, focus_ring, focus_visible},
    theme::hsla,
};

pub use crate::widgets::MenuAction as OnMenu;

/// The theme at the scale of the surface being drawn.
#[derive(Clone)]
pub struct Look {
    pub theme: Theme,
    k: f32,
}

impl Look {
    pub fn new(cx: &App) -> Self {
        Self { theme: Theme::of(cx).clone(), k: 1.0 }
    }

    /// Everything drawn `k` times larger.
    /// With another theme (the dock has its own).
    pub fn of(theme: Theme) -> Self {
        Self { theme, k: 1.0 }
    }

    /// The surface's own scale factor, for sizes the theme does not scale (glyph sizes).
    pub fn scale(&self) -> f32 {
        self.k
    }

    pub fn px(&self, value: f32) -> Pixels {
        self.theme.px(value * self.k)
    }

    pub fn primary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_primary)
    }

    pub fn secondary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_secondary)
    }

    pub fn tertiary(&self) -> Hsla {
        hsla(self.theme.tokens().colors.text_tertiary)
    }

    pub fn accent(&self) -> Hsla {
        hsla(self.theme.tokens().colors.accent)
    }

    /// A neutral wash of the text colour: tracks, tiles, dividers.
    pub fn ink(&self, alpha: f32) -> Hsla {
        Hsla { a: alpha, ..self.primary() }
    }

    /// Everything fine.
    pub fn ok(&self) -> Hsla {
        rgb(0x2FBF71).into()
    }

    /// Text in the "everything fine" colour, darker on light themes so it stays readable.
    pub fn ok_text(&self) -> Hsla {
        rgb(if self.theme.is_dark() { 0x4ADE80 } else { 0x15803D }).into()
    }

    pub fn warn(&self) -> Hsla {
        rgb(0xF2A31B).into()
    }

    pub fn warn_text(&self) -> Hsla {
        rgb(if self.theme.is_dark() { 0xFBBF24 } else { 0xC2410C }).into()
    }

    pub fn bad(&self) -> Hsla {
        rgb(0xE5484D).into()
    }

    pub fn bad_text(&self) -> Hsla {
        rgb(if self.theme.is_dark() { 0xF87171 } else { 0xC9252C }).into()
    }

    pub fn info(&self) -> Hsla {
        rgb(0x2F6BEB).into()
    }

    pub fn semibold(&self) -> FontWeight {
        self.theme.semibold()
    }

    pub fn bold(&self) -> FontWeight {
        FontWeight::BOLD
    }

    /// A line of text.
    pub fn text(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        div()
            .whitespace_nowrap()
            .text_size(self.px(size))
            .line_height(self.px((size * 1.3).round()))
            .text_color(color)
            .child(text.into())
    }

    /// A line that is cut with an ellipsis when it does not fit. The clip leaves room under
    /// the line for the tail of a "g", which takes no space.
    pub fn clipped(&self, text: impl Into<SharedString>, size: f32, color: Hsla) -> Div {
        let tail = self.px(TAIL);
        self.text(text, size, color).overflow_hidden().text_ellipsis().min_w_0().pb(tail).mb(-tail)
    }
}

/// What a letter hangs under its line (design px).
pub const TAIL: f32 = 3.0;

/// A glyph or brand mark of `icons/logos/` in `color`.
pub fn icon(look: &Look, name: &str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .flex_none()
        .path(if name == "github" {
            format!("icons/logos/{name}.svg")
        } else {
            zuno_core::icons::style_path(look.theme.tokens().icons, "logos", name)
        })
        .size(look.px(size))
        .text_color(color)
        .into_any_element()
}

/// The refresh arrows: they turn while `turning` and finish their last turn slowing down.
#[derive(IntoElement)]
pub struct Turning {
    pub id: ElementId,
    pub look: Look,
    pub glyph: &'static str,
    pub size: f32,
    pub color: Hsla,
    pub turning: bool,
}

/// Degrees per second of the refresh arrows.
const TURN_SPEED: f32 = 420.0;
/// The last turn slows down over at least this many degrees.
const TURN_REST: f32 = 90.0;

#[derive(Clone, Copy, Debug, Default)]
enum Turn {
    #[default]
    Rest,
    /// Turning since then.
    On(Instant),
    /// Slowing down since then, from these degrees to those.
    Ending(Instant, f32, f32),
}

impl Turn {
    /// The angle at `now`, stepping to the next state when `turning` changes or the turn is over.
    fn step(&mut self, turning: bool, now: Instant) -> f32 {
        let secs = |from: &Instant| now.saturating_duration_since(*from).as_secs_f32();
        match self {
            Turn::On(since) if turning => secs(since) * TURN_SPEED % 360.0,
            Turn::On(since) => {
                let from = secs(since) * TURN_SPEED % 360.0;
                *self = Turn::Ending(now, from, ((from + TURN_REST) / 360.0).ceil() * 360.0);
                from
            }
            _ if turning => {
                *self = Turn::On(now);
                0.0
            }
            Turn::Ending(since, from, to) => {
                // It starts at the speed of the turn and stops at rest.
                let t = secs(since) * TURN_SPEED / (2.0 * (*to - *from));
                if t >= 1.0 {
                    *self = Turn::Rest;
                    return 0.0;
                }
                *from + (*to - *from) * (1.0 - (1.0 - t) * (1.0 - t))
            }
            Turn::Rest => 0.0,
        }
    }
}

impl RenderOnce for Turning {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let still = Transition::data(cx).duration.is_zero();
        let state = window.use_keyed_state(self.id, cx, |_, _| Turn::Rest);
        let (angle, moving) = state.update(cx, |turn, _| {
            let angle = turn.step(self.turning && !still, Instant::now());
            (angle, !matches!(turn, Turn::Rest))
        });
        if moving {
            zuno_ui::motion::frame(window, cx);
        }
        svg()
            .flex_none()
            .path(zuno_core::icons::style_path(self.look.theme.tokens().icons, "logos", self.glyph))
            .size(self.look.px(self.size))
            .text_color(self.color)
            .with_transformation(Transformation::rotate(radians(angle.to_radians())))
    }
}

/// A short text that changes: the old one leaves upwards and the new one rises into its place.
#[derive(IntoElement)]
pub struct Figure {
    pub id: ElementId,
    pub look: Look,
    pub text: SharedString,
    pub size: f32,
    pub color: Hsla,
    pub weight: FontWeight,
}

impl RenderOnce for Figure {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = swap(self.id, self.text.clone(), self.text, window, cx);
        let shift = (1.0 - shown.opacity) * self.size * if shown.leaving { -0.35 } else { 0.35 };
        self.look
            .text(shown.value, self.size, self.color)
            .numeric()
            .font_weight(self.weight)
            .relative()
            .top(self.look.px(shift))
            .opacity(shown.opacity)
    }
}

/// Makes `el` a control that does `act` on a click or from the keyboard, spoken as `label`, with
/// the shared hover, press and focus looks.
#[allow(clippy::too_many_arguments)]
pub fn control(
    el: Div,
    id: impl Into<ElementId>,
    look: &Look,
    radius: Pixels,
    label: impl Into<SharedString>,
    act: impl Fn(&mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let focus = focus_handle(&id, window, cx);
    let ring = focus_visible(&focus, window);
    let act = Rc::new(act);
    let key = act.clone();
    el.id(id)
        .relative()
        .role(Role::Button)
        .aria_label(label.into())
        .track_focus(&focus)
        .key_context(CONTEXT)
        .rounded(radius)
        .pressable(&look.theme)
        .when(ring, |el| el.child(focus_ring(&look.theme, radius, -2.0)))
        .on_click(move |_, _, cx| act(cx))
        .on_action(move |_: &Activate, _, cx| key(cx))
}

/// Draws one item of a [`Stack`].
pub type DrawRow<T> = Rc<dyn Fn(&T, &mut Window, &mut App) -> AnyElement>;

/// Lays `items` one under another, `height` design px each, in a box as tall as they are: they come,
/// go and change place, and the box follows.
#[derive(IntoElement)]
pub struct Stack<T: Clone + 'static> {
    pub id: ElementId,
    pub look: Look,
    pub items: Vec<(String, T)>,
    pub height: f32,
    pub draw: DrawRow<T>,
}

impl<T: Clone + 'static> RenderOnce for Stack<T> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let count = self.items.len() as f32;
        let tall = animate(child_id(&self.id, "tall"), count, Transition::data(cx), window, cx);
        let shown = rows(self.id, self.items, window, cx);
        let look = &self.look;
        div().relative().w_full().h(look.px(tall * self.height)).children(
            shown
                .into_iter()
                .map(|row| {
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(look.px(row.place * self.height))
                        .h(look.px(self.height))
                        .opacity(row.opacity)
                        .child((self.draw)(&row.item, window, cx))
                        .into_any_element()
                })
                .collect::<Vec<_>>(),
        )
    }
}

/// A person's initial in a coloured circle (no avatar is downloaded).
pub fn avatar(look: &Look, name: &str, size: f32) -> Div {
    const PALETTE: [u32; 6] = [0x8B5CF6, 0x10B981, 0xF59E0B, 0xEC4899, 0x3B82F6, 0xE07A5F];
    let hash = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let letter = name.chars().next().map_or('?', |c| c.to_ascii_uppercase());
    div()
        .flex_none()
        .size(look.px(size))
        .rounded_full()
        .bg(rgb(PALETTE[hash as usize % PALETTE.len()]))
        .flex()
        .items_center()
        .justify_center()
        .text_size(look.px(size * 0.5))
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(0xFFFFFF))
        .child(letter.to_string())
}

/// Avatars overlapping each other, the first on top, with a ring that blends into `backdrop`.
pub fn avatar_stack(look: &Look, names: &[String], size: f32, offset: f32, backdrop: Hsla) -> Div {
    let width = size + offset * names.len().saturating_sub(1) as f32;
    let mut out = div().flex_none().relative().w(look.px(width)).h(look.px(size));
    for (i, name) in names.iter().enumerate().rev() {
        out = out.child(
            div()
                .absolute()
                .left(look.px(offset * i as f32 - 1.5))
                .top(look.px(-1.5))
                .size(look.px(size + 3.0))
                .rounded_full()
                .bg(backdrop)
                .flex()
                .items_center()
                .justify_center()
                .child(avatar(look, name, size)),
        );
    }
    out
}

/// Thin bars, one per entry: `colors[i]` for each, `gap` px apart, filling the width of the row.
pub fn bars(look: &Look, colors: &[Hsla], height: f32, gap: f32, radius: f32) -> Div {
    div().w_full().h(look.px(height)).flex().gap(look.px(gap)).children(
        colors.iter().map(|&color| div().flex_1().min_w(look.px(1.0)).h_full().rounded(look.px(radius)).bg(color)),
    )
}

/// A ring around a `size` px square, its parts `(fraction of the circle, colour)` laid clockwise
/// from the top over a faint track. Absolutely placed: put it in a relative parent.
pub fn ring(look: &Look, size: f32, width: f32, parts: Vec<(f32, Hsla)>, track: Hsla) -> Div {
    let scale = look.theme.tokens().ui_scale * look.k;
    let arc = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let center = bounds.center();
            let (x, y) = (f32::from(center.x), f32::from(center.y));
            let radius = (size / 2.0 - width / 2.0) * scale;
            let stroke = |from: f32, to: f32, color: Hsla, window: &mut Window| {
                let steps = (((to - from).abs() * 96.0).ceil() as usize).max(2);
                let points: Vec<Point<Pixels>> = (0..=steps)
                    .map(|i| {
                        let a = (-90.0 + 360.0 * (from + (to - from) * i as f32 / steps as f32)).to_radians();
                        point(px(x + radius * a.cos()), px(y + radius * a.sin()))
                    })
                    .collect();
                let mut path = PathBuilder::fill().with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: width * scale,
                    line_cap: LineCap::Butt,
                    ..StrokeOptions::default()
                }));
                path.add_polygon(&points, to - from >= 0.999);
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            stroke(0.0, 1.0, track, window);
            let mut at = 0.0;
            for (fraction, color) in &parts {
                if *fraction > 0.0 {
                    // A hair of gap between neighbours when there is more than one part.
                    let gap = if parts.iter().filter(|p| p.0 > 0.0).count() > 1 { 0.008 } else { 0.0 };
                    stroke(at + gap, (at + fraction - gap).max(at + gap + 0.001), *color, window);
                }
                at += fraction;
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full();
    div().absolute().left_0().top_0().size(look.px(size)).child(arc)
}

/// Opens an address in the default browser, off the UI thread (ShellExecute can wait).
pub fn open(url: impl Into<String>) {
    let url = url.into();
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    std::thread::spawn(move || {
        if let Err(e) = zuno_core::launch::open_url(&url) {
            eprintln!("address not opened: {e}");
        }
    });
}

// ---- Settings pages ---------------------------------------------------------------------------------

pub fn card(look: &Look) -> Div {
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    div()
        .flex()
        .flex_col()
        .gap(look.px(10.0))
        .p(look.px(14.0))
        .rounded(look.px(8.0))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(vec![theme.ring(c.card_stroke)])
}

/// One of the side by side cards; they wrap when the window is narrow.
pub fn column(look: &Look, title: SharedString, hint: Option<AnyElement>, min: f32) -> Div {
    card(look).flex_1().min_w(look.px(min)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(look.text(title, 13.0, look.primary()).font_weight(look.semibold()))
            .children(hint),
    )
}

pub fn label(look: &Look, title: SharedString, description: Option<SharedString>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(look.text(title, 12.0, look.primary()).whitespace_normal())
        .children(description.map(|d| look.text(d, 11.0, look.tertiary()).whitespace_normal()))
}

pub fn row(look: &Look) -> Div {
    div().flex().items_center().gap(look.px(10.0))
}

pub fn rule(look: &Look) -> Div {
    div().h(look.px(1.0)).bg(look.ink(0.06))
}

/// A small caption above a control.
pub fn field(look: &Look, title: SharedString) -> Div {
    div().flex().flex_col().gap(look.px(4.0)).child(look.text(title, 11.0, look.tertiary()))
}

pub fn toggle<S: Fn(bool, &mut App) + 'static>(
    id: impl Into<ElementId>,
    name: SharedString,
    on: bool,
    apply: S,
) -> Toggle {
    Toggle::new(id, on, name).on_change(move |value, _, cx| apply(value, cx))
}

/// A dropdown over `options`; `apply` gets the chosen value.
pub fn dropdown<T: Clone + PartialEq + 'static, S: Fn(T, &mut App) + 'static>(
    id: &'static str,
    name: SharedString,
    options: Vec<(T, SharedString)>,
    current: &T,
    apply: S,
) -> Dropdown {
    let selected = options.iter().position(|(v, _)| v == current).unwrap_or(0);
    let labels = options.iter().map(|(_, l)| l.clone()).collect();
    let values: Vec<T> = options.into_iter().map(|(v, _)| v).collect();
    Dropdown::new(id, labels, selected, name).on_change(move |i, _, cx| {
        if let Some(value) = values.get(i) {
            apply(value.clone(), cx);
        }
    })
}

/// Options side by side, the chosen one lifted.
pub fn segmented<T: Copy + PartialEq + 'static, S: Fn(T, &mut App) + Clone + 'static>(
    look: &Look,
    id: &'static str,
    options: &[(T, SharedString)],
    current: T,
    apply: S,
) -> Div {
    let labels = options.iter().map(|(_, text)| text.clone()).collect();
    let chosen = options.iter().position(|(value, _)| *value == current);
    let raised = hsla(look.theme.tokens().colors.card_solid);
    segments(look, id, labels, chosen, raised, true).children(options.iter().enumerate().map(|(i, (value, text))| {
        let (value, apply) = (*value, apply.clone());
        segment(look, text.clone(), chosen == Some(i), true)
            .id((id, i))
            .cursor_pointer()
            .on_click(move |_, _, cx| apply(value, cx))
    }))
}

/// The track of a segmented control and the `raised` card under its choice, which glides to
/// another one behind the labels. Its children are the [`segment`]s.
pub fn segments(
    look: &Look,
    id: &'static str,
    labels: Vec<SharedString>,
    chosen: Option<usize>,
    raised: Hsla,
    stretch: bool,
) -> Div {
    let shadow = look.theme.shadow(&Shadow::new(0.0, 1.0, 2.0, look.theme.tokens().colors.shadow));
    let card = div().size_full().rounded(look.px(4.0)).bg(raised).shadow(vec![shadow]);
    let mut card = chosen.map(|i| Lit::new(SharedString::from(format!("{id}-raised")), i, card));
    let row = |el: Div| el.flex().p(look.px(2.0)).gap(look.px(2.0));
    // The same row with unseen labels, so its places are as wide as the real ones.
    let places = labels.into_iter().enumerate().map(|(i, label)| {
        let on = chosen == Some(i);
        let lit = if on { card.take() } else { None };
        segment(look, label, on, stretch).text_color(Hsla::transparent_black()).relative().children(lit)
    });
    let places = row(div().absolute().inset_0()).children(places.collect::<Vec<_>>());
    row(div().relative().flex_none()).rounded(look.px(6.0)).bg(look.ink(0.04)).child(places)
}

/// One label of a segmented control.
pub fn segment(look: &Look, label: SharedString, on: bool, stretch: bool) -> Div {
    let text = look.text(label, 11.0, if on { look.primary() } else { look.tertiary() });
    div()
        .h(look.px(24.0))
        .px(look.px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .when(stretch, |el| el.flex_1())
        .child(if on { text.font_weight(look.semibold()) } else { text })
}

/// A text field's state: it commits on Enter and when it loses focus.
pub struct Text {
    pub input: Entity<InputState>,
    _events: Subscription,
}

/// The keyed text field `key`, filled with `current` when created. `commit` gets the trimmed text
/// and the field (to empty it after an add).
pub fn text_field(
    key: impl Into<ElementId>,
    current: &str,
    label: SharedString,
    commit: impl Fn(String, &Entity<InputState>, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let current = current.to_string();
    let placeholder = label.clone();
    let state = window.use_keyed_state(key.into(), cx, move |window, cx| {
        let input = SearchInput::state(window, cx);
        input.update(cx, |input, cx| {
            input.set_placeholder(placeholder, window, cx);
            input.set_value(current.clone(), window, cx);
        });
        let events = cx.subscribe_in(&input, window, move |_: &mut Text, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let text = input.read(cx).value().trim().to_string();
                commit(text, input, window, cx);
            }
        });
        Text { input, _events: events }
    });
    let input = state.read(cx).input.clone();
    crate::hub::ui::field(&input, label, 30.0, window, cx)
}

/// The raised card of a panel or desktop surface, with the right-click menu wired.
#[allow(clippy::too_many_arguments)]
pub fn surface(
    look: &Look,
    id: &'static str,
    radius: f32,
    pad: f32,
    fill_height: bool,
    on_menu: OnMenu,
    body: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let focus = focus_handle(&ElementId::from(id), window, cx);
    let ring = focus_visible(&focus, window);
    let theme = &look.theme;
    let c = &theme.tokens().colors;
    let corner = look.px(theme.corners(radius));
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let key = on_menu.clone();
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .key_context(CONTEXT)
        .w_full()
        .min_w_0()
        .when(fill_height, |el| el.h_full().min_h_0().flex().flex_col().overflow_hidden())
        .p(look.px(pad))
        .rounded(corner)
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .text_color(hsla(c.text_primary))
        .child(body)
        .when(ring, |el| el.child(focus_ring(theme, corner, 1.0)))
        .on_mouse_down(MouseButton::Right, move |e, window, cx| {
            cx.stop_propagation();
            on_menu(e.position, window, cx);
        })
        .on_action(move |_: &ShowContextMenu, window, cx| key(window.mouse_position(), window, cx))
        .into_any_element()
}

/// White ink for text on a saturated fill (badges).
pub fn text_on_color() -> Hsla {
    rgb(0xFFFFFF).into()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_refresh_arrows_end_their_turn_at_rest() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut turn = Turn::default();
        assert_eq!(turn.step(false, start), 0.0);
        assert_eq!(turn.step(true, start), 0.0);
        assert!((turn.step(true, at(500)) - 210.0).abs() < 0.1);
        // The answer is there: on from where it is, slower and slower, to a whole turn.
        let mut last = turn.step(false, at(500));
        assert!((last - 210.0).abs() < 0.1);
        let mut pace = f32::MAX;
        for ms in (510..1210).step_by(10) {
            let angle = turn.step(false, at(ms));
            assert!(angle > last && angle - last <= pace + 0.01, "{ms} ms: {last} -> {angle}");
            (pace, last) = (angle - last, angle);
        }
        assert!(last > 355.0 && last <= 360.0, "{last}");
        assert_eq!(turn.step(false, at(1300)), 0.0);
        assert!(matches!(turn, Turn::Rest));
    }
}
