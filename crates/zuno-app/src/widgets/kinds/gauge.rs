//! Small graphic pieces several widgets share: a progress ring, a value that eases only when it
//! jumps, and text of two sizes on one baseline.

use std::time::Instant;

use zuno_shell::gpui::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement as _, PathBuilder, PathStyle, Pixels,
    Point, SharedString, StrokeOptions, Styled as _, Window, canvas, div, font, point, px,
};
use zuno_ui::{
    Theme,
    motion::{Transition, Tween},
};

/// A stroked line through `points`, `width` thick.
pub fn stroke(points: &[Point<Pixels>], closed: bool, width: Pixels, color: Hsla, window: &mut Window) {
    let mut path = PathBuilder::fill()
        .with_style(PathStyle::Stroke(StrokeOptions { line_width: f32::from(width), ..Default::default() }));
    path.add_polygon(points, closed);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

fn arc(center: Point<Pixels>, radius: f32, sweep: f32) -> Vec<Point<Pixels>> {
    let (x, y) = (f32::from(center.x), f32::from(center.y));
    (0..=64)
        .map(|i| {
            let a = (-90.0 + sweep * i as f32 / 64.0).to_radians();
            point(px(x + radius * a.cos()), px(y + radius * a.sin()))
        })
        .collect()
}

/// A ring filling its box: the track all round and `fraction` of it in `color` from the top.
pub fn ring(theme: &Theme, outer: f32, width: f32, fraction: f32, color: Hsla, track: Hsla) -> AnyElement {
    let (width, radius) = (theme.px(width), theme.px((outer - width) / 2.0));
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (sweep, color) in [(360.0, track), (360.0 * fraction.clamp(0.0, 1.0), color)] {
                if sweep > 0.0 {
                    let points = arc(bounds.center(), f32::from(radius), sweep);
                    stroke(&points, sweep >= 360.0, width, color, window);
                }
            }
        },
    )
    .absolute()
    .left_0()
    .top_0()
    .size_full()
    .into_any_element()
}

/// A value that counts in steps of at most `step`: those apply at once (a countdown never asks for
/// frames), anything larger eases to the new value.
#[cfg_attr(not(any(feature = "focus", feature = "game-reminders")), allow(dead_code))]
pub fn jump(
    id: impl Into<ElementId>,
    target: f32,
    step: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    jump_from(id, target, target, step, transition, window, cx)
}

/// [`jump`] for something that appears: the first time it eases from `from`.
pub fn jump_from(
    id: impl Into<ElementId>,
    from: f32,
    target: f32,
    step: f32,
    transition: Transition,
    window: &mut Window,
    cx: &mut App,
) -> f32 {
    let state = window.use_keyed_state(id.into(), cx, |_, _| Tween::settled(from));
    let now = Instant::now();
    let (value, running) = state.update(cx, |tween, _| {
        if (target - tween.to).abs() > step {
            tween.retarget(target, transition, now);
        } else if tween.is_running(now) {
            tween.to = target;
        } else {
            *tween = Tween::settled(target);
        }
        (tween.value_at(now), tween.is_running(now))
    });
    if running {
        zuno_ui::motion::frame(window, cx);
    }
    value
}

/// A run of [`on_baseline`].
pub struct Run {
    pub text: SharedString,
    /// Logical px before the interface scale.
    pub size: f32,
    pub weight: FontWeight,
    pub color: Hsla,
}

/// Texts of different sizes side by side on one baseline, `gap` apart. GPUI's `items_baseline`
/// lines up the bottoms of the boxes instead, which leaves the smaller text low.
pub fn on_baseline(theme: &Theme, gap: f32, runs: Vec<Run>, window: &Window) -> Div {
    let largest = runs.iter().map(|r| r.size).fold(0.0, f32::max);
    let height = theme.px((largest * 1.3).round());
    let text = window.text_system();
    // From the middle of a line to its baseline: glyphs are centred by ascent and descent.
    let below = |run: &Run| {
        let id = text.resolve_font(&zuno_shell::gpui::Font { weight: run.weight, ..font(theme.font_family()) });
        let size = theme.px(run.size);
        (text.ascent(id, size) - text.descent(id, size).abs()) / 2.0
    };
    let deepest = runs.iter().map(&below).fold(px(0.0), Pixels::max);
    div().flex().gap(theme.px(gap)).h(height).children(runs.into_iter().map(|run| {
        let drop = deepest - below(&run);
        div()
            .relative()
            .top(drop)
            .h(height)
            .line_height(height)
            .whitespace_nowrap()
            .text_size(theme.px(run.size))
            .font_weight(run.weight)
            .text_color(run.color)
            .child(run.text)
    }))
}
