//! Settings › Widgets › Subscriptions: widget options, the list with pause toggles, the editor of
//! one subscription and the catalog of common services. The editor works on a draft: nothing is
//! stored until Save, and editing without touching the next charge keeps the stored anchor.

use std::path::{Path, PathBuf};

use gpui_base::input::InputEvent;
use zuno_core::{
    dialog,
    widgets::{
        self, Date, WidgetKind,
        subs::{
            Category, Data, HIGHLIGHTS, MAX_EVERY, Options, PaidWith, Repeat, Row, Subscription, money,
            presets::{self, Preset},
        },
    },
};
use zuno_shell::gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Role, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _,
};
use zuno_ui::{
    InputState, Theme,
    components::{Button, ContextMenu, Dropdown, Glyph, MenuEntry, SearchInput, Toggle},
    i18n::{plural, t, t_with},
    motion::{Transition, animate, swap},
    style::{focus_ring, mix},
    theme::{TextSize, hsla},
};

use super::{
    Hub,
    catalog::{self, Catalog, Offer, Setup},
    edit, widget_header,
};
use crate::{
    hub::{
        home::on_hub,
        ui::{self, handler, interactive},
    },
    state::Store,
    widgets::{
        exchange,
        kinds::subscriptions::{approximate, logo, month_short, rates},
    },
};

/// Services the catalog shows before a search (with "Custom" they fill the designed grid).
const CATALOG_FIRST: usize = 11;
/// Width of the catalog's tiles.
const TILE: f32 = 86.0;
/// Days-before choices of "Remind me".
const REMINDERS: [u32; 4] = [1, 2, 3, 7];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Next,
    Name,
    Price,
}

/// The subscription in the editor.
struct Draft {
    /// What is stored, `None` for a new one.
    original: Option<Subscription>,
    entry: Subscription,
    /// An image copied next to the config for this draft, dropped again if it is not kept.
    uploaded: Option<PathBuf>,
}

struct Menu {
    id: String,
    at: Point<Pixels>,
    open: bool,
}

pub struct SubsUi {
    name: Entity<InputState>,
    plan: Entity<InputState>,
    price: Entity<InputState>,
    date: Entity<InputState>,
    every: Entity<InputState>,
    search: Entity<InputState>,
    catalog: Catalog,
    draft: Option<Draft>,
    sort: Sort,
    menu: Option<Menu>,
    failed: bool,
}

impl SubsUi {
    pub fn new(window: &mut Window, cx: &mut Context<Hub>) -> Self {
        let field = |cx: &mut Context<Hub>, window: &mut Window| SearchInput::state(window, cx);
        let (name, plan, price, date, every, search) = (
            field(cx, window),
            field(cx, window),
            field(cx, window),
            field(cx, window),
            field(cx, window),
            field(cx, window),
        );
        for state in [&name, &plan, &price, &date] {
            cx.subscribe_in(state, window, |hub, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => hub.save_subscription(window, cx),
                _ => {}
            })
            .detach();
        }
        cx.subscribe_in(&every, window, |hub, state, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                let value = state.read(cx).value().trim().parse::<u32>().ok();
                if let (Some(draft), Some(every)) = (hub.settings.subs.draft.as_mut(), value) {
                    draft.entry.every = every.clamp(1, MAX_EVERY);
                }
                cx.notify();
            }
        })
        .detach();
        {
            let state = &search;
            cx.subscribe_in(state, window, |_, _, event: &InputEvent, _, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            name,
            plan,
            price,
            date,
            every,
            search,
            catalog: Catalog::new(window, cx),
            draft: None,
            sort: Sort::Next,
            menu: None,
            failed: false,
        }
    }

    pub fn reset(&mut self) {
        self.draft = None;
        self.menu = None;
        self.failed = false;
    }
}

/// Where uploaded logos are kept.
fn logos_dir(cx: &App) -> PathBuf {
    Store::of(cx).data_dir().join("subscriptions")
}

fn parse_price(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() {
        return Some(0.0);
    }
    money::parse(text)
}

fn price_text(price: f64, currency: &str) -> String {
    if price == 0.0 { String::new() } else { format!("{price:.*}", money::decimals(currency)) }
}

fn currencies(current: &str) -> Vec<(String, SharedString)> {
    money::choices(current).into_iter().map(|code| (code.clone(), money::label(&code).into())).collect()
}

/// A row as the widget would draw it, for the logo tile and the dates.
fn row_of(entry: &Subscription, cx: &App) -> Row {
    let shown = Subscription { paused: false, show: true, ..entry.clone() };
    let data = Data::build(&[shown], &Options::default(), &Store::of(cx).apps, widgets::today(), None);
    data.rows.into_iter().next().expect("an active, shown entry has a row")
}

impl Hub {
    /// Opens Settings › Subscriptions on the first subscription (when the page is shown).
    pub(super) fn open_subs_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        rates::look(cx);
        let first = Store::of(cx).config.subscriptions().and_then(|(entries, _)| entries.first().map(|e| e.id.clone()));
        self.edit_subscription(first, window, cx);
    }

    /// Loads a subscription into the editor (`None`: a new one starting today).
    pub fn edit_subscription(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let stored = id.and_then(|id| {
            Store::of(cx).config.subscriptions().and_then(|(entries, _)| entries.iter().find(|e| e.id == id).cloned())
        });
        match stored {
            Some(entry) => self.load_draft(Some(entry.clone()), entry, window, cx),
            None => {
                let mut entry = Subscription::blank(widgets::today());
                if let Some((_, options)) = Store::of(cx).config.subscriptions() {
                    entry.currency = options.currency.clone();
                }
                self.load_draft(None, entry, window, cx)
            }
        }
        self.settings.subs.name.update(cx, |s, cx| s.focus(window, cx));
    }

    fn load_draft(
        &mut self,
        original: Option<Subscription>,
        entry: Subscription,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.discard_upload(cx);
        // An existing entry shows its next charge: typing nothing new keeps the anchor.
        let next = if original.is_some() { entry.next_renewal(widgets::today()) } else { entry.date };
        let ui = &mut self.settings.subs;
        ui.name.update(cx, |s, cx| s.set_value(entry.name.clone(), window, cx));
        ui.plan.update(cx, |s, cx| s.set_value(entry.plan.clone(), window, cx));
        ui.price.update(cx, |s, cx| s.set_value(price_text(entry.price, &entry.currency), window, cx));
        ui.date.update(cx, |s, cx| s.set_value(next.to_string(), window, cx));
        ui.every.update(cx, |s, cx| s.set_value(entry.every.to_string(), window, cx));
        ui.failed = false;
        ui.draft = Some(Draft { original, entry, uploaded: None });
        cx.notify();
    }

    /// A catalog preset fills the draft's name, logo, plan, price and cycle.
    fn use_preset(&mut self, preset: &Preset, window: &mut Window, cx: &mut Context<Self>) {
        let (original, date) = match &self.settings.subs.draft {
            Some(d) => (d.original.clone(), Date::parse(self.settings.subs.date.read(cx).value().trim())),
            None => (None, None),
        };
        let mut entry = Subscription::from_preset(preset, date.unwrap_or_else(widgets::today));
        if let Some(original) = &original {
            entry.id = original.id.clone();
            entry.date = original.date;
            entry.paused = original.paused;
            entry.show = original.show;
            entry.remind = original.remind;
            entry.paid_with = original.paid_with;
            entry.currency = original.currency.clone();
        }
        let keep_date = date.is_some() || original.is_some();
        self.load_draft(original, entry, window, cx);
        if let Some(date) = date.filter(|_| keep_date) {
            self.settings.subs.date.update(cx, |s, cx| s.set_value(date.to_string(), window, cx));
        }
    }

    fn discard_upload(&mut self, cx: &App) {
        if let Some(path) = self.settings.subs.draft.as_mut().and_then(|d| d.uploaded.take())
            && path.starts_with(logos_dir(cx))
        {
            let _ = std::fs::remove_file(path);
        }
    }

    fn cancel_subscription(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let original = self.settings.subs.draft.as_ref().and_then(|d| d.original.clone());
        match original {
            Some(entry) => self.load_draft(Some(entry.clone()), entry, window, cx),
            None => {
                self.discard_upload(cx);
                self.settings.subs.draft = None;
                cx.notify();
            }
        }
    }

    pub(super) fn save_subscription(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ui = &self.settings.subs;
        let Some(draft) = &ui.draft else { return };
        let (name, plan) = (ui.name.read(cx).value().trim().to_string(), ui.plan.read(cx).value().trim().to_string());
        let (date_text, price) = (ui.date.read(cx).value().trim().to_string(), ui.price.read(cx).value().to_string());
        let (Some(date), Some(price), false) = (Date::parse(&date_text), parse_price(&price), name.is_empty()) else {
            self.settings.subs.failed = true;
            cx.notify();
            return;
        };
        let mut entry = draft.entry.clone();
        let today = widgets::today();
        // An untouched next charge keeps the original anchor, so a 31st stays the 31st in longer months.
        entry.date = match &draft.original {
            Some(original) if date == original.next_renewal(today) => original.date,
            _ => date,
        };
        entry.name = name;
        entry.plan = plan;
        entry.price = price;
        let (old_logo, new_logo) = (draft.original.as_ref().and_then(|o| o.logo.clone()), entry.logo.clone());
        match edit(cx, |c| c.save_subscription(entry)) {
            Some(id) => {
                rates::look(cx);
                if old_logo != new_logo
                    && let Some(old) = old_logo.map(PathBuf::from).filter(|p| p.starts_with(logos_dir(cx)))
                {
                    let _ = std::fs::remove_file(old);
                }
                if let Some(d) = self.settings.subs.draft.as_mut() {
                    d.uploaded = None;
                }
                self.edit_subscription(Some(id), window, cx);
            }
            None => {
                self.settings.subs.failed = true;
                cx.notify();
            }
        }
    }

    fn delete_subscription(&mut self, id: String, cx: &mut Context<Self>) {
        let logo = Store::of(cx)
            .config
            .subscriptions()
            .and_then(|(entries, _)| entries.iter().find(|e| e.id == id).and_then(|e| e.logo.clone()));
        edit(cx, |c| c.remove_subscription(&id));
        if let Some(path) = logo.map(PathBuf::from).filter(|p| p.starts_with(logos_dir(cx))) {
            let _ = std::fs::remove_file(path);
        }
        if self.settings.subs.draft.as_ref().and_then(|d| d.original.as_ref()).is_some_and(|o| o.id == id) {
            self.settings.subs.draft = None;
        }
        cx.notify();
    }

    fn use_logo_file(&mut self, path: &Path, cx: &mut Context<Self>) {
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
        if !["png", "jpg", "jpeg", "webp", "svg"].contains(&extension.as_str()) {
            return;
        }
        let dir = logos_dir(cx);
        let target = dir.join(format!("logo-{}.{extension}", widgets::games::time::unix_now()));
        if let Err(e) = std::fs::create_dir_all(&dir).and_then(|()| std::fs::copy(path, &target).map(|_| ())) {
            eprintln!("logo not saved: {e}");
            return;
        }
        self.discard_upload(cx);
        if let Some(draft) = self.settings.subs.draft.as_mut() {
            draft.entry.logo = Some(target.to_string_lossy().into_owned());
            draft.uploaded = Some(target);
        }
    }

    fn pick_logo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, label) = (t(cx, "subs.logo.dialog"), t(cx, "subs.logo.type"));
        self.ask(
            move |owner| dialog::pick_image(owner, &title, &label),
            |hub, path, _, cx| hub.use_logo_file(Path::new(&path), cx),
            window,
            cx,
        );
    }

    fn open_subs_menu(&mut self, id: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.settings.subs.menu = Some(Menu { id, at, open: true });
        cx.notify();
    }

    fn draft_mut(&mut self, f: impl FnOnce(&mut Subscription)) {
        if let Some(draft) = self.settings.subs.draft.as_mut() {
            f(&mut draft.entry);
        }
    }
}

// ---- The page ----------------------------------------------------------------------------------

fn pane_surface(theme: &Theme) -> Div {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    div()
        .flex()
        .flex_col()
        .gap(theme.px(10.0))
        .p(theme.px(14.0))
        .rounded(theme.px(theme.card_radius()))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
}

fn card_pane(theme: &Theme) -> Div {
    pane_surface(theme).w_full()
}

fn pane(theme: &Theme, basis: f32) -> Div {
    pane_surface(theme)
        .flex_grow(1.0)
        .flex_basis(theme.px(basis))
        .min_w(theme.px(basis * 0.8))
        .max_w(theme.px(basis * 1.3))
}

fn caption(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme.text_size(TextSize::Small))
        .font_weight(theme.semibold())
        .text_color(hsla(theme.tokens().colors.text_secondary))
        .child(text.into())
}

fn hint(theme: &Theme, text: impl Into<SharedString>) -> Div {
    div()
        .text_size(theme.text_size(TextSize::Small))
        .text_color(hsla(theme.tokens().colors.text_tertiary))
        .child(text.into())
}

fn labelled(theme: &Theme, label: SharedString, control: impl IntoElement) -> Div {
    div().flex_1().min_w_0().flex().flex_col().gap(theme.px(5.0)).child(caption(theme, label)).child(control)
}

fn switch(
    theme: &Theme,
    id: &'static str,
    label: SharedString,
    checked: bool,
    apply: impl Fn(&mut Hub, bool, &mut Context<Hub>) + 'static,
    cx: &mut Context<Hub>,
) -> Div {
    let view = cx.entity().downgrade();
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(theme.px(10.0))
        .child(div().flex_1().text_size(theme.text_size(TextSize::Caption)).child(label.clone()))
        .child(Toggle::new(id, checked, label).on_change(move |value, _, cx| {
            let _ = view.update(cx, |hub, cx| {
                apply(hub, value, cx);
                cx.notify();
            });
        }))
}

/// A dropdown that sets part of the draft.
fn choose<T: Clone + PartialEq + 'static>(
    id: &'static str,
    name: SharedString,
    choices: Vec<(T, SharedString)>,
    (current, width): (T, f32),
    apply: impl Fn(&mut Hub, T, &mut Context<Hub>) + 'static,
    cx: &mut Context<Hub>,
) -> Dropdown {
    let selected = choices.iter().position(|(v, _)| *v == current).unwrap_or(0);
    let labels = choices.iter().map(|(_, l)| l.clone()).collect();
    let view = cx.entity().downgrade();
    Dropdown::new(id, labels, selected, name).width(width).on_change(move |index, _, cx| {
        if let Some((value, _)) = choices.get(index) {
            let value = value.clone();
            let _ = view.update(cx, |hub, cx| {
                apply(hub, value, cx);
                cx.notify();
            });
        }
    })
}

fn cycle_text(entry: &Subscription, cx: &App) -> SharedString {
    let (single, many) = match entry.repeat {
        Repeat::Weekly => ("subs.cycle.weekly", "subs.cycle.everyWeeks"),
        Repeat::Monthly => ("subs.cycle.monthly", "subs.cycle.everyMonths"),
        Repeat::Yearly => ("subs.cycle.yearly", "subs.cycle.everyYears"),
    };
    if entry.every <= 1 { t(cx, single) } else { plural(cx, many, u64::from(entry.every), &[]) }
}

fn options_card(options: &Options, theme: &Theme, cx: &mut Context<Hub>) -> AnyElement {
    let c = &theme.tokens().colors;
    let mut shadows = vec![theme.ring(c.card_stroke)];
    shadows.extend(theme.shadows(&theme.tokens().shadows.card_raised));
    let highlight = HIGHLIGHTS.iter().map(|&n| (n, plural(cx, "subs.days", u64::from(n), &[]))).collect::<Vec<_>>();
    let currencies = currencies(&options.currency);
    let selected = options.currency.clone();
    let currency = choose(
        "subs-opt-currency",
        t(cx, "subs.opt.currency"),
        currencies,
        (selected, 120.0),
        |_, code, cx| {
            edit(cx, |c| c.edit_subscription_options(|o| o.currency = code.clone()));
            rates::look(cx);
        },
        cx,
    );
    let highlight = choose(
        "subs-opt-highlight",
        t(cx, "subs.opt.highlight"),
        highlight,
        (options.highlight, 120.0),
        |_, n, cx| {
            edit(cx, |c| c.edit_subscription_options(|o| o.highlight = n));
        },
        cx,
    );
    let toggles = div()
        .flex()
        .flex_col()
        .justify_center()
        .gap(theme.px(8.0))
        .child(switch(
            theme,
            "subs-opt-paid",
            t(cx, "subs.opt.showPaid"),
            options.show_paid,
            |_, v, cx| {
                edit(cx, |c| c.edit_subscription_options(|o| o.show_paid = v));
            },
            cx,
        ))
        .child(switch(
            theme,
            "subs-opt-yearly",
            t(cx, "subs.opt.yearly"),
            options.yearly_as_monthly,
            |_, v, cx| {
                edit(cx, |c| c.edit_subscription_options(|o| o.yearly_as_monthly = v));
            },
            cx,
        ));
    div()
        .flex()
        .gap(theme.px(16.0))
        .p(theme.px(14.0))
        .rounded(theme.px(theme.card_radius()))
        .bg(theme.gradient(&theme.tokens().gradients.card))
        .shadow(shadows)
        .child(labelled(theme, t(cx, "subs.opt.highlight"), highlight))
        .child(labelled(theme, t(cx, "subs.opt.currency"), currency))
        .child(toggles.flex_none().min_w(theme.px(210.0)))
        .into_any_element()
}

fn sorted(
    entries: &[Subscription],
    sort: Sort,
    query: &str,
    today: Date,
    worth: impl Fn(&Subscription) -> f64,
) -> Vec<Subscription> {
    let needle = query.trim().to_lowercase();
    let mut list: Vec<Subscription> =
        entries.iter().filter(|e| needle.is_empty() || e.name.to_lowercase().contains(&needle)).cloned().collect();
    match sort {
        Sort::Next => list.sort_by_key(|e| (e.paused, e.next_renewal(today), e.name.to_lowercase())),
        Sort::Name => list.sort_by_key(|e| e.name.to_lowercase()),
        Sort::Price => list.sort_by(|a, b| worth(b).total_cmp(&worth(a)).then_with(|| a.name.cmp(&b.name))),
    }
    list
}

fn list_row(
    entry: &Subscription,
    selected: bool,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let id: ElementId = SharedString::from(format!("subs-list:{}", entry.id)).into();
    let (target, menu_target, pause_id) = (entry.id.clone(), entry.id.clone(), entry.id.clone());
    let (el, i) = interactive(
        id.clone(),
        t_with(cx, "widgets.subscriptions.edit", &[("name", &entry.name)]),
        Some(handler(on_hub(cx, move |hub, window, cx| hub.edit_subscription(Some(target.clone()), window, cx)))),
        window,
        cx,
    );
    let today = widgets::today();
    let sub: SharedString = if entry.paused {
        t(cx, "subs.paused")
    } else {
        let date = entry.next_renewal(today);
        t_with(
            cx,
            "subs.row.next",
            &[("cycle", &cycle_text(entry, cx)), ("date", &format!("{} {}", month_short(cx, date.month), date.day))],
        )
    };
    let tile = row_of(entry, cx);
    let dim = entry.paused;
    let on = ui::chosen(&id, selected, window, cx);
    let toggle = Toggle::new(
        SharedString::from(format!("subs-pause:{}", entry.id)),
        !entry.paused,
        t_with(cx, "subs.pause", &[("name", &entry.name)]),
    )
    .on_change(move |on, _, cx| {
        edit(cx, |c| c.pause_subscription(&pause_id, !on));
        rates::look(cx);
    });
    let el = el
        .flex()
        .items_center()
        .gap(s(10.0))
        .px(s(10.0))
        .py(s(7.0))
        .rounded(theme.radius_control())
        .tooltip(zuno_ui::components::Tooltip::text(t(cx, "subs.rightClick")))
        .bg(mix(hsla(c.subtle_hover).opacity(i.hover), hsla(c.accent_glow), on))
        .when(on > 0.0, |el| el.shadow(vec![theme.ring(c.accent.with_opacity(0.4 * on))]))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |hub, e: &MouseDownEvent, _, cx| hub.open_subs_menu(menu_target.clone(), e.position, cx)),
        )
        .child(div().when(dim, |el| el.opacity(0.5)).child(logo(theme, &tile, 28.0)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .when(dim, |el| el.opacity(0.55))
                .child(
                    ui::ellipsis(entry.name.clone())
                        .flex_none()
                        .text_size(theme.text_size(TextSize::Caption))
                        .font_weight(theme.semibold()),
                )
                .child(
                    ui::ellipsis(sub)
                        .flex_none()
                        .text_size(theme.text_size(TextSize::Small))
                        .text_color(hsla(c.text_tertiary)),
                ),
        )
        .child(
            div()
                .flex_none()
                .when(dim, |el| el.opacity(0.55))
                .text_size(theme.text_size(TextSize::Caption))
                .font_weight(FontWeight::BOLD)
                .child(SharedString::from(money::format(entry.price, &entry.currency))),
        )
        .child(toggle)
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
    ui::measure(&id, el, window, cx).into_any_element()
}

fn list_pane(
    ui: &SubsUi,
    entries: &[Subscription],
    options: &Options,
    theme: &Theme,
    window: &mut Window,
    cx: &mut Context<Hub>,
) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let today = widgets::today();
    let (query, sort) = (ui.search.read(cx).value().to_string(), ui.sort);
    let selected = ui.draft.as_ref().and_then(|d| d.original.as_ref()).map(|o| o.id.clone());
    let search = SearchInput::new("subs-search", &ui.search, t(cx, "subs.search"));
    let sorts = [(Sort::Next, "subs.sort.next"), (Sort::Name, "subs.sort.name"), (Sort::Price, "subs.sort.price")]
        .map(|(v, key)| (v, t(cx, key)))
        .to_vec();
    let sort_menu =
        choose("subs-sort", t(cx, "subs.sort"), sorts, (sort, 150.0), |hub, v, _| hub.settings.subs.sort = v, cx);
    let note = rates::note(entries, options, cx);
    let day = exchange::rates(cx);
    let monthly = options.monthly_total(entries, day);
    let converted = options.foreign(entries).iter().any(|code| options.in_totals(1.0, code, day).is_some());
    let monthly = approximate(money::format(monthly, &options.currency), converted);
    let worth = |e: &Subscription| options.in_totals(e.price, &e.currency, day).unwrap_or(e.price);
    let sorted = sorted(entries, sort, &query, today, worth);
    let add = Button::secondary("subs-add", t(cx, "subs.add"))
        .glyph("plus")
        .on_click(on_hub(cx, |hub, window, cx| hub.edit_subscription(None, window, cx)));
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(theme.text_size(TextSize::Body))
                .font_weight(FontWeight::BOLD)
                .child(t(cx, "widgets.subscriptions")),
        )
        .child(add);
    let rows: Vec<AnyElement> =
        sorted.iter().map(|e| list_row(e, selected.as_deref() == Some(e.id.as_str()), theme, window, cx)).collect();
    let empty = rows.is_empty();
    card_pane(theme)
        .child(head)
        .child(
            div()
                .flex()
                .items_center()
                .gap(s(8.0))
                .child(div().flex_1().min_w_0().flex().child(search))
                .child(sort_menu),
        )
        .child(div().flex().flex_col().gap(s(2.0)).children(rows))
        .when(empty, |el| el.child(hint(theme, t(cx, "subs.list.empty"))))
        .child(
            div()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pt(s(8.0))
                        .border_t_1()
                        .border_color(hsla(c.stroke))
                        .child(
                            div()
                                .text_size(theme.text_size(TextSize::Small))
                                .text_color(hsla(c.text_secondary))
                                .child(t(cx, "subs.monthlyTotal")),
                        )
                        .child(
                            div()
                                .text_size(theme.text_size(TextSize::Body))
                                .font_weight(FontWeight::BOLD)
                                .child(SharedString::from(monthly)),
                        ),
                )
                .child(rates_line(note, theme, window, cx)),
        )
}

/// The exchange rates the total was converted with, or why there are none.
fn rates_line(note: Option<(SharedString, bool)>, theme: &Theme, window: &mut Window, cx: &mut App) -> Div {
    let c = &theme.tokens().colors;
    let height =
        animate("subs-rates-height", if note.is_some() { 14.0 } else { 0.0 }, Transition::data(cx), window, cx);
    let line = swap("subs-rates", note.clone(), note, window, cx);
    div().h(theme.px(height)).overflow_hidden().children(line.value.map(|(text, bad)| {
        let color = if bad { c.text_primary } else { c.text_tertiary };
        ui::ellipsis(text).text_size(theme.text_size(TextSize::Small)).text_color(hsla(color)).opacity(line.opacity)
    }))
}

fn segments(draft: &Subscription, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let custom = draft.every != 1;
    let choices: [(&str, &str, bool); 4] = [
        ("subs-cycle-weekly", "subs.repeat.weekly", !custom && draft.repeat == Repeat::Weekly),
        ("subs-cycle-monthly", "subs.repeat.monthly", !custom && draft.repeat == Repeat::Monthly),
        ("subs-cycle-yearly", "subs.repeat.yearly", !custom && draft.repeat == Repeat::Yearly),
        ("subs-cycle-custom", "subs.repeat.custom", custom),
    ];
    let chosen = choices.iter().position(|(_, _, on)| *on);
    let surface = div().rounded(s(4.0)).bg(hsla(c.control)).shadow(theme.shadows(&theme.tokens().shadows.control));
    let light = ui::segment_light("subs-cycle", chosen, choices.len(), s(2.0), s(2.0), surface, window, cx);
    let mut items = Vec::new();
    for (index, (id, key, on)) in choices.into_iter().enumerate() {
        let label = t(cx, key);
        let element: ElementId = id.into();
        let (el, i) = interactive(
            element.clone(),
            label.clone(),
            Some(handler(on_hub(cx, move |hub, window, cx| {
                match index {
                    0..=2 => {
                        let repeat = [Repeat::Weekly, Repeat::Monthly, Repeat::Yearly][index];
                        hub.draft_mut(|e| {
                            e.repeat = repeat;
                            e.every = 1;
                        });
                        hub.settings.subs.every.update(cx, |s, cx| s.set_value("1", window, cx));
                    }
                    _ => {
                        hub.draft_mut(|e| e.every = 2);
                        hub.settings.subs.every.update(cx, |s, cx| {
                            s.set_value("2", window, cx);
                            s.focus(window, cx);
                        });
                    }
                }
                cx.notify();
            }))),
            window,
            cx,
        );
        let el = el
            .role(Role::RadioButton)
            .h(s(26.0))
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius_control())
            .text_size(theme.text_size(TextSize::Small))
            .map(|el| {
                if on {
                    el.font_weight(theme.semibold())
                } else {
                    el.bg(hsla(c.subtle_hover).opacity(i.hover)).text_color(hsla(c.text_tertiary))
                }
            })
            .child(label)
            .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
        items.push(div().flex_1().child(ui::measure(&element, el, window, cx).w_full()).into_any_element());
    }
    div()
        .relative()
        .flex()
        .gap(s(2.0))
        .p(s(2.0))
        .rounded(s(6.0))
        .bg(hsla(c.subtle))
        .children(light)
        .children(items)
        .into_any_element()
}

/// The editor's "Delete": danger text without a surface.
fn delete_link(id: String, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> AnyElement {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let label = t(cx, "subs.delete");
    let element: ElementId = "subs-delete".into();
    let (el, i) = interactive(
        element.clone(),
        label.clone(),
        Some(handler(on_hub(cx, move |hub, _, cx| hub.delete_subscription(id.clone(), cx)))),
        window,
        cx,
    );
    let el = el
        .flex()
        .items_center()
        .gap(s(6.0))
        .h(s(30.0))
        .px(s(6.0))
        .rounded(theme.radius_control())
        .bg(hsla(c.subtle_hover).opacity(i.hover))
        .text_size(theme.text_size(TextSize::Caption))
        .text_color(hsla(c.danger))
        .child(Glyph::new("trash").size(13.0).color(hsla(c.danger)))
        .child(label)
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
    ui::measure(&element, el, window, cx).into_any_element()
}

fn editor_pane(ui: &SubsUi, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let Some(draft) = &ui.draft else {
        return pane(theme, 360.0)
            .child(
                div()
                    .text_size(theme.text_size(TextSize::Body))
                    .font_weight(FontWeight::BOLD)
                    .child(t(cx, "subs.edit.title")),
            )
            .child(hint(theme, t(cx, "subs.edit.none")));
    };
    let entry = draft.entry.clone();
    let existing = draft.original.as_ref().map(|o| o.id.clone());
    let (name, plan, price, date, every, failed) =
        (ui.name.clone(), ui.plan.clone(), ui.price.clone(), ui.date.clone(), ui.every.clone(), ui.failed);
    let date_value = Date::parse(date.read(cx).value().trim());
    let valid = !name.read(cx).value().trim().is_empty() && date_value.is_some();
    let tile = row_of(&entry, cx);
    let title =
        t(cx, if existing.is_some() { "widgets.subscriptions.editTitle" } else { "widgets.subscriptions.addTitle" });

    let logo_row = div().flex().items_center().gap(s(12.0)).child(logo(theme, &tile, 56.0)).child(
        div()
            .flex()
            .flex_col()
            .gap(s(6.0))
            .child(caption(theme, t(cx, "subs.logo")))
            .child(
                div()
                    .flex()
                    .gap(s(8.0))
                    .child(
                        Button::secondary("subs-upload", t(cx, "subs.logo.upload"))
                            .glyph("uploadLine")
                            .on_click(on_hub(cx, |hub, window, cx| hub.pick_logo(window, cx))),
                    )
                    .child(
                        Button::secondary("subs-from-catalog", t(cx, "subs.logo.catalog"))
                            .glyph("apps")
                            .on_click(on_hub(cx, |hub, window, cx| hub.settings.subs.catalog.focus(window, cx))),
                    ),
            )
            .child(hint(theme, t(cx, "subs.logo.hint"))),
    );
    let text_field = |state: &Entity<InputState>, key: &str, window: &mut Window, cx: &mut Context<Hub>| {
        ui::field(state, t(cx, key), 32.0, window, cx).into_any_element()
    };
    let currencies = currencies(&entry.currency);
    let currency = choose(
        "subs-currency",
        t(cx, "subs.currency"),
        currencies,
        (entry.currency.clone(), 160.0),
        |hub, code, _| hub.draft_mut(|e| e.currency = code),
        cx,
    );
    // "Then Jan 13, Feb 13, Mar 13 …" from the typed date.
    let then = date_value.map(|d| {
        let probe = Subscription { date: d, ..entry.clone() };
        let dates: Vec<String> = (1..=3)
            .map(|n| {
                let next = probe.occurrence(n);
                format!("{} {}", month_short(cx, next.month), next.day)
            })
            .collect();
        t_with(cx, "subs.then", &[("dates", &dates.join(", "))])
    });
    let categories = Category::ALL.map(|v| (v, t(cx, v.key()))).to_vec();
    let paid = PaidWith::ALL.map(|v| (v, t(cx, v.key()))).to_vec();
    let reminders =
        REMINDERS.iter().map(|&n| (n, plural(cx, "subs.remind.before", u64::from(n), &[]))).collect::<Vec<_>>();
    let remind_on = entry.remind.is_some();
    let remove = existing.clone().map(|id| delete_link(id, theme, window, cx));
    let buttons = div()
        .flex()
        .items_center()
        .gap(s(8.0))
        .pt(s(4.0))
        .children(remove)
        .child(div().flex_1())
        .child(
            Button::secondary("subs-cancel", t(cx, "widgets.subscriptions.cancel"))
                .on_click(on_hub(cx, |hub, window, cx| hub.cancel_subscription(window, cx))),
        )
        .child(
            Button::primary("subs-save", t(cx, "widgets.subscriptions.save"))
                .disabled(!valid)
                .on_click(on_hub(cx, |hub, window, cx| hub.save_subscription(window, cx))),
        );
    let rule = || div().h(s(1.0)).w_full().bg(hsla(c.stroke));
    pane(theme, 360.0)
        .child(div().text_size(theme.text_size(TextSize::Body)).font_weight(FontWeight::BOLD).child(title))
        .child(logo_row)
        .child(
            div()
                .flex()
                .gap(s(10.0))
                .child(labelled(
                    theme,
                    t(cx, "widgets.subscriptions.name"),
                    text_field(&name, "widgets.subscriptions.name.placeholder", window, cx),
                ))
                .child(labelled(theme, t(cx, "subs.plan"), text_field(&plan, "subs.plan", window, cx))),
        )
        .child(
            div()
                .flex()
                .gap(s(10.0))
                .child(labelled(theme, t(cx, "subs.price"), text_field(&price, "subs.price", window, cx)))
                .child(labelled(theme, t(cx, "subs.currency"), currency)),
        )
        .child(caption(theme, t(cx, "subs.cycle")))
        .child(segments(&entry, theme, window, cx))
        .child(
            div()
                .flex()
                .gap(s(10.0))
                .child(labelled(
                    theme,
                    t(cx, "subs.nextCharge"),
                    ui::field(&date, SharedString::from("YYYY-MM-DD"), 32.0, window, cx)
                        .gap(s(8.0))
                        .child(Glyph::new("calendarLine").size(14.0).color(hsla(c.text_secondary))),
                ))
                .child(labelled(
                    theme,
                    t(cx, "subs.every"),
                    ui::field(&every, SharedString::from("1"), 32.0, window, cx).gap(s(6.0)).child(
                        div()
                            .flex_none()
                            .text_size(theme.text_size(TextSize::Small))
                            .text_color(hsla(c.text_tertiary))
                            .child(t(
                                cx,
                                match entry.repeat {
                                    Repeat::Weekly => "subs.unit.week",
                                    Repeat::Monthly => "subs.unit.month",
                                    Repeat::Yearly => "subs.unit.year",
                                },
                            )),
                    ),
                )),
        )
        .children(then.map(|text| hint(theme, text)))
        .child(
            div()
                .flex()
                .gap(s(10.0))
                .child(labelled(
                    theme,
                    t(cx, "subs.category"),
                    choose(
                        "subs-category",
                        t(cx, "subs.category"),
                        categories,
                        (entry.category, 160.0),
                        |hub, v, _| hub.draft_mut(|e| e.category = v),
                        cx,
                    ),
                ))
                .child(labelled(
                    theme,
                    t(cx, "subs.paidWith"),
                    choose(
                        "subs-paid",
                        t(cx, "subs.paidWith"),
                        paid,
                        (entry.paid_with, 160.0),
                        |hub, v, _| hub.draft_mut(|e| e.paid_with = v),
                        cx,
                    ),
                )),
        )
        .child(rule())
        .child(switch(
            theme,
            "subs-trial",
            t(cx, "subs.trial.label"),
            entry.trial,
            |hub, v, _| hub.draft_mut(|e| e.trial = v),
            cx,
        ))
        .child(switch(
            theme,
            "subs-remind",
            t(cx, "subs.remind"),
            remind_on,
            |hub, v, _| hub.draft_mut(|e| e.remind = v.then_some(3)),
            cx,
        ))
        .when(remind_on, |el| {
            el.child(labelled(
                theme,
                t(cx, "subs.remind.when"),
                choose(
                    "subs-remind-when",
                    t(cx, "subs.remind.when"),
                    reminders,
                    (entry.remind.unwrap_or(3), 240.0),
                    |hub, v, _| hub.draft_mut(|e| e.remind = Some(v)),
                    cx,
                ),
            ))
        })
        .child(rule())
        .child(switch(
            theme,
            "subs-show",
            t(cx, "subs.show"),
            entry.show,
            |hub, v, _| hub.draft_mut(|e| e.show = v),
            cx,
        ))
        .when(failed, |el| {
            el.child(
                div()
                    .id("subs-error")
                    .role(Role::Alert)
                    .text_size(theme.text_size(TextSize::Small))
                    .text_color(hsla(c.danger))
                    .child(t(cx, "widgets.subscriptions.saveFailed")),
            )
        })
        .child(buttons)
}

fn catalog_pane(ui: &SubsUi, theme: &Theme, window: &mut Window, cx: &mut Context<Hub>) -> Div {
    let c = &theme.tokens().colors;
    let s = |v: f32| theme.px(v);
    let custom_id: ElementId = "subs-preset-custom".into();
    let (custom, i) = interactive(
        custom_id.clone(),
        t(cx, "subs.catalog.custom"),
        Some(handler(on_hub(cx, |hub, window, cx| hub.edit_subscription(None, window, cx)))),
        window,
        cx,
    );
    let custom = catalog::tile(custom, TILE, i.hover, theme)
        .child(
            div()
                .size(s(22.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(s(11.0))
                .shadow(vec![theme.ring(c.stroke_strong)])
                .child(Glyph::new("plus").size(12.0).color(hsla(c.text_secondary))),
        )
        .child(
            div()
                .text_size(theme.text_size(TextSize::Small))
                .text_color(hsla(c.text_secondary))
                .child(t(cx, "subs.catalog.custom")),
        )
        .when(i.ring, |el| el.child(focus_ring(theme, theme.radius_control(), 0.0)));
    let custom = ui::measure(&custom_id, custom, window, cx).into_any_element();
    // Only the categories that have services.
    let groups: Vec<Category> =
        Category::ALL.into_iter().filter(|g| presets::ALL.iter().any(|p| p.category == *g)).collect();
    let offers = presets::search(&ui.catalog.query(cx))
        .into_iter()
        .map(|p| Offer {
            id: p.id,
            name: p.name,
            label: p.short,
            group: groups.iter().position(|g| *g == p.category).unwrap_or_default(),
            on: false,
        })
        .collect();
    let setup = Setup {
        key: "subs-catalog",
        of: |hub| &mut hub.settings.subs.catalog,
        search: t(cx, "subs.catalog.search"),
        groups: groups.iter().map(|g| t(cx, g.key())).collect(),
        first: CATALOG_FIRST,
        tile_width: TILE,
        extra: Some(custom),
    };
    let mark = |offer: &Offer, theme: &Theme, _: &mut App| {
        let row = Row {
            id: String::new(),
            name: offer.name.into(),
            plan: String::new(),
            logo: Some(presets::logo_ref(offer.id)),
            icon: None,
            price: 0.0,
            currency: "USD".into(),
            worth: None,
            next: widgets::today(),
            days: 0,
            progress: 0.0,
            trial: false,
            category: Category::default(),
        };
        logo(theme, &row, catalog::MARK)
    };
    let choose = |id: &'static str, hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>| {
        if let Some(preset) = presets::ALL.iter().find(|p| p.id == id) {
            hub.use_preset(preset, window, cx);
        }
    };
    card_pane(theme)
        .child(
            div().text_size(theme.text_size(TextSize::Body)).font_weight(FontWeight::BOLD).child(t(cx, "subs.catalog")),
        )
        .child(catalog::grid(&ui.catalog, setup, offers, mark, choose, window, cx))
        .child(hint(theme, t(cx, "subs.catalog.hint")))
}

/// The whole page, below the settings header.
pub fn page(hub: &mut Hub, window: &mut Window, cx: &mut Context<Hub>) -> Vec<AnyElement> {
    let theme = Theme::of(cx).clone();
    let config = Store::of(cx).config.clone();
    let Some((entries, options)) = config.subscriptions() else {
        return vec![widget_header(WidgetKind::Subscriptions, "settings.widgets.subscriptions.desc", None, cx)];
    };
    let header = widget_header(WidgetKind::Subscriptions, "subs.desc", Some(options_card(options, &theme, cx)), cx);
    let left_col = div()
        .flex_grow(1.0)
        .flex_basis(theme.px(380.0))
        .min_w(theme.px(304.0))
        .max_w(theme.px(494.0))
        .flex()
        .flex_col()
        .gap(theme.px(16.0))
        .child(list_pane(&hub.settings.subs, entries, options, &theme, window, cx))
        .child(catalog_pane(&hub.settings.subs, &theme, window, cx));
    let panes = div().flex().flex_wrap().items_start().gap(theme.px(16.0)).child(left_col).child(editor_pane(
        &hub.settings.subs,
        &theme,
        window,
        cx,
    ));
    vec![header, panes.into_any_element()]
}

/// The list's right-click menu.
pub fn overlays(hub: &Hub, cx: &mut Context<Hub>) -> Option<AnyElement> {
    let menu = hub.settings.subs.menu.as_ref()?;
    let paused = Store::of(cx)
        .config
        .subscriptions()
        .and_then(|(entries, _)| entries.iter().find(|e| e.id == menu.id))
        .is_some_and(|e| e.paused);
    let (pause, copy, remove) = (menu.id.clone(), menu.id.clone(), menu.id.clone());
    let entries = vec![
        MenuEntry::new(
            t(cx, if paused { "subs.menu.resume" } else { "subs.menu.pause" }),
            on_hub(cx, move |_, _, cx| {
                edit(cx, |c| c.pause_subscription(&pause, !paused));
            }),
        ),
        MenuEntry::new(
            t(cx, "subs.menu.duplicate"),
            on_hub(cx, move |hub, window, cx| {
                let new = edit(cx, |c| c.duplicate_subscription(&copy));
                if let Some(new) = new {
                    hub.edit_subscription(Some(new), window, cx);
                }
            }),
        ),
        MenuEntry::new(
            t(cx, "widgets.subscriptions.delete"),
            on_hub(cx, move |hub, _, cx| hub.delete_subscription(remove.clone(), cx)),
        )
        .danger(),
    ];
    let close = on_hub(cx, |hub, _, cx| {
        if let Some(menu) = hub.settings.subs.menu.as_mut() {
            menu.open = false;
            cx.notify();
        }
    });
    Some(ContextMenu::new("subs-menu", menu.open, menu.at, entries, close).into_any_element())
}
