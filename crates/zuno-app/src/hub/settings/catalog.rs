//! A widget's catalog in its settings page: a search box, optional groups to filter by and a grid of
//! tiles. At rest it shows the first few; the rest unfold on request, by group or by searching.

use gpui_base::input::InputEvent;
use zuno_shell::gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, Toggled, Window, div, prelude::FluentBuilder as _, px,
};
use zuno_ui::{
    InputState, Theme,
    components::{Glyph, SearchInput},
    i18n::{t, t_with},
    motion::{Transition, animate, animate_from, child_id},
    style::{bounds_state, focus_ring, mix},
    theme::hsla,
};

use super::Hub;
use crate::hub::{
    home::on_hub,
    ui::{self, handler, interactive},
};

pub struct Catalog {
    query: Entity<InputState>,
    /// Index of the group shown alone.
    group: Option<usize>,
    /// Every entry shows, not only the first ones.
    unfolded: bool,
}

/// Something the catalog offers.
pub struct Offer {
    /// Unique in its catalog.
    pub id: &'static str,
    /// For screen readers.
    pub name: &'static str,
    pub label: &'static str,
    pub group: usize,
    /// Already in use; a click takes it out.
    pub on: bool,
}

/// How one page uses the catalog.
pub struct Setup {
    /// Prefix of its element ids.
    pub key: &'static str,
    /// The page's catalog, to change it from a click.
    pub of: fn(&mut Hub) -> &mut Catalog,
    pub search: SharedString,
    /// Names of the groups; none hides the filter.
    pub groups: Vec<SharedString>,
    /// Entries shown at rest.
    pub first: usize,
    pub tile_width: f32,
    /// Closes the grid.
    pub extra: Option<AnyElement>,
}

impl Catalog {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let query = SearchInput::state(window, cx);
        cx.subscribe_in(&query, window, |_, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        })
        .detach();
        Self { query, group: None, unfolded: false }
    }

    pub fn query(&self, cx: &App) -> String {
        self.query.read(cx).value().to_string()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.query.update(cx, |s, cx| s.focus(window, cx));
    }
}

/// The search box, the filter and the grid. `offers` are the ones that match [`Catalog::query`];
/// `mark` draws one's picture and `choose` runs on a click.
pub fn grid(
    catalog: &Catalog,
    setup: Setup,
    offers: Vec<Offer>,
    mark: impl Fn(&Offer, &Theme, &mut App) -> AnyElement,
    choose: impl Fn(&'static str, &mut Hub, &mut Window, &mut Context<Hub>) + Copy + 'static,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let theme = Theme::of(cx).clone();
    let s = |v: f32| theme.px(v);
    let c = &theme.tokens().colors;
    let (key, of) = (setup.key, setup.of);
    let searching = !catalog.query(cx).trim().is_empty();
    // A search looks everywhere.
    let group = catalog.group.filter(|_| !searching);
    let total = offers.len();
    let all = searching || group.is_some() || catalog.unfolded;
    let shown = offers.into_iter().filter(|o| group.is_none_or(|g| o.group == g)).enumerate();
    let mut tiles: Vec<AnyElement> = Vec::new();
    for (index, offer) in shown.take(if all { usize::MAX } else { setup.first }) {
        let id: ElementId = SharedString::from(format!("{key}:{}", offer.id)).into();
        // Tiles come in one after another, the ones already there stay.
        let delay = if index < setup.first { 0.0 } else { ((index - setup.first) as f32 * 0.02).min(0.6) };
        let arrived = animate_from(child_id(&id, "in"), 0.0, 1.0, Transition::data(cx), window, cx);
        let arrived = ((arrived - delay) / (1.0 - delay)).clamp(0.0, 1.0);
        let on = animate_from(
            child_id(&id, "on"),
            f32::from(u8::from(offer.on)),
            f32::from(u8::from(offer.on)),
            Transition::enter(cx),
            window,
            cx,
        );
        let choice = offer.id;
        let (el, i) = interactive(
            id.clone(),
            offer.name,
            Some(handler(on_hub(cx, move |hub, window, cx| choose(choice, hub, window, cx)))),
            window,
            cx,
        );
        let el = tile(el, setup.tile_width, i.hover, &theme)
            .opacity(arrived)
            .when(offer.on, |el| el.aria_toggled(Toggled::True))
            .when(on > 0.0, |el| el.child(badge(on, &theme)))
            .child(mark(&offer, &theme, cx))
            .child(
                ui::ellipsis(offer.label)
                    .flex_none()
                    .max_w(s(setup.tile_width - 8.0))
                    .text_size(s(10.0))
                    .text_color(hsla(c.text_secondary)),
            )
            .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 0.0)));
        tiles.push(ui::measure(&id, el, window, cx).into_any_element());
    }
    let nothing = tiles.is_empty().then(|| {
        div().w_full().text_size(s(11.0)).text_color(hsla(c.text_tertiary)).child(t(cx, "settings.catalog.none"))
    });
    tiles.extend(setup.extra);
    let filter = (!setup.groups.is_empty() && !searching).then(|| {
        let names = std::iter::once((None, t(cx, "settings.catalog.all")))
            .chain(setup.groups.iter().cloned().enumerate().map(|(i, name)| (Some(i), name)));
        let chips: Vec<_> = names
            .map(|(target, name)| {
                let id = SharedString::from(format!("{key}-group:{}", target.map_or(-1, |i| i as i32)));
                let pick = move |hub: &mut Hub, _: &mut Window, cx: &mut Context<Hub>| {
                    of(hub).group = target;
                    cx.notify();
                };
                chip(id.into(), name, catalog.group == target, pick, &theme, window, cx)
            })
            .collect();
        div().flex().flex_wrap().gap(s(4.0)).children(chips)
    });
    let fold = (!searching && group.is_none() && total > setup.first).then(|| {
        let unfolded = catalog.unfolded;
        let label = if unfolded {
            t(cx, "settings.catalog.less")
        } else {
            t_with(cx, "settings.catalog.more", &[("count", &total)])
        };
        let id: ElementId = SharedString::from(format!("{key}-fold")).into();
        let on = on_hub(cx, move |hub: &mut Hub, _, cx| {
            let catalog = of(hub);
            catalog.unfolded = !catalog.unfolded;
            cx.notify();
        });
        let (el, i) = interactive(id.clone(), label.clone(), Some(handler(on)), window, cx);
        let turn = animate(child_id(&id, "turn"), f32::from(u8::from(unfolded)), Transition::data(cx), window, cx);
        let el = el
            .h(s(30.0))
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(s(6.0))
            .rounded(s(8.0))
            .bg(hsla(c.subtle_hover).opacity(i.hover))
            .text_size(s(11.0))
            .font_weight(theme.semibold())
            .text_color(hsla(c.text_secondary))
            .child(label)
            .child(Glyph::new("chevronDown").size(12.0).rotated(turn * 180.0).color(hsla(c.text_secondary)))
            .when(i.ring, |el| el.child(focus_ring(&theme, s(8.0), 0.0)));
        ui::measure(&id, el, window, cx)
    });
    div()
        .flex()
        .flex_col()
        .gap(s(10.0))
        .child(div().flex().child(SearchInput::new(format!("{key}-search"), &catalog.query, setup.search)))
        .children(filter)
        .child(unrolled(
            SharedString::from(format!("{key}-grid")).into(),
            div().flex().flex_wrap().gap(s(8.0)).children(nothing).children(tiles),
            window,
            cx,
        ))
        .children(fold)
}

/// A tick in the corner of a tile in use, growing with `on`, over an accent outline.
fn badge(on: f32, theme: &Theme) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let accent = hsla(c.accent);
    let side = 16.0 * on;
    let tick = div()
        .absolute()
        .top(s(13.0 - side / 2.0))
        .right(s(13.0 - side / 2.0))
        .size(s(side))
        .flex()
        .items_center()
        .justify_center()
        .rounded(s(side / 2.0))
        .bg(accent)
        .child(Glyph::new("check").size(10.0 * on).color(hsla(c.text_on_accent)));
    let outline = div().absolute().inset_0().rounded(s(8.0)).border(px(1.5)).border_color(accent).opacity(on);
    div().absolute().inset_0().child(outline).child(tick)
}

/// The surface every tile of the grid shares.
pub fn tile<E: Styled>(el: E, width: f32, hover: f32, theme: &Theme) -> E {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    el.w(s(width))
        .h(s(70.0))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(s(6.0))
        .rounded(s(8.0))
        .bg(hsla(c.subtle_hover).opacity(0.5 + 0.5 * hover))
        .shadow(vec![theme.ring(c.stroke)])
}

fn chip(
    id: ElementId,
    name: SharedString,
    on: bool,
    pick: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) + 'static,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let (el, i) = interactive(id.clone(), name.clone(), Some(handler(on_hub(cx, pick))), window, cx);
    let lit = ui::chosen(&id, on, window, cx);
    let el = el
        .aria_toggled(if on { Toggled::True } else { Toggled::False })
        .h(s(24.0))
        .px(s(9.0))
        .flex()
        .items_center()
        .rounded(s(12.0))
        .bg(mix(hsla(c.subtle_hover).opacity(0.5 + 0.5 * i.hover), hsla(c.accent), lit))
        .text_size(s(11.0))
        .text_color(mix(hsla(c.text_secondary), hsla(c.text_on_accent), lit))
        .child(name)
        .when(i.ring, |el| el.child(focus_ring(theme, s(12.0), 1.0)));
    ui::measure(&id, el, window, cx)
}

/// `content` in a box whose height follows it smoothly.
fn unrolled(id: ElementId, content: Div, window: &mut Window, cx: &mut App) -> Div {
    /// Room for the tiles' outlines, which the box would clip.
    const RIM: f32 = 2.0;
    let state = bounds_state(&id, window, cx);
    let known = state.read(cx).map(|b| f32::from(b.size.height));
    let measured = div()
        .on_children_prepainted(move |bounds, window, cx| {
            let bounds = bounds.first().copied();
            if state.read(cx).map(|b| b.size.height) != bounds.map(|b| b.size.height) {
                state.update(cx, |s, _| *s = bounds);
                window.request_animation_frame();
            }
        })
        .flex_none()
        .child(content.p(px(RIM)));
    let height = known.map(|h| animate(child_id(&id, "height"), h, Transition::enter(cx), window, cx));
    div().m(px(-RIM)).when_some(height, |el, h| el.h(px(h)).overflow_hidden()).child(measured)
}

/// Side of a tile's picture.
pub const MARK: f32 = 26.0;
