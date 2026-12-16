//! Context menu for dock widget wells (right-click): Widget settings, independent Panel and
//! Desktop surface toggles, and Remove from dock. Drawn in the dock's overlay layer so
//! `fit_window`, `SetWindowRgn`, and `pointer_over_dock` include it just like the hover previews
//! and app card.

use zuno_core::widgets::WidgetKind;
use zuno_shell::gpui::{
    AnyElement, Bounds, Context, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels, Point,
    Role, StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px, size,
};
use zuno_ui::{
    Theme,
    i18n::t,
    theme::{TextSize, hsla},
};

use super::{Control, Dock, Mode, flyout};
use crate::{
    app::{HubRequest, Input, Inputs},
    state::Store,
    widgets::Desktop,
};

const WIDTH: f32 = 204.0;
const PAD: f32 = 4.0;
const ROW_H: f32 = 28.0;
const SEP_H: f32 = 9.0;

#[derive(Clone, Debug)]
pub struct WellMenu {
    pub kind: WidgetKind,
    pub target: Option<crate::widgets::MenuTarget>,
    /// Anchor x on the dock canvas, logical px.
    pub anchor_x: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    EditTarget,
    Settings,
    ShowInPanel,
    RemoveFromPanel,
    PlaceOnDesktop,
    RemoveFromDesktop,
    RemoveFromDock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpecEntry {
    id: &'static str,
    label_key: &'static str,
    separated: bool,
    action: Action,
}

fn build_entries(
    target_label: Option<&'static str>,
    has_settings: bool,
    in_panel: bool,
    on_desktop: bool,
) -> Vec<SpecEntry> {
    let mut entries = Vec::with_capacity(5);
    let mut sep_next = false;
    if let Some(label_key) = target_label {
        entries.push(SpecEntry { id: "dock-wmenu-target", label_key, separated: false, action: Action::EditTarget });
        sep_next = true;
    }
    if has_settings {
        entries.push(SpecEntry {
            id: "dock-wmenu-settings",
            label_key: "widgets.settings",
            separated: sep_next,
            action: Action::Settings,
        });
        sep_next = false;
    }
    entries.push(if in_panel {
        SpecEntry {
            id: "dock-wmenu-panel",
            label_key: "widgets.menu.removeFromPanel",
            separated: sep_next,
            action: Action::RemoveFromPanel,
        }
    } else {
        SpecEntry {
            id: "dock-wmenu-panel",
            label_key: "widgets.menu.showInPanel",
            separated: sep_next,
            action: Action::ShowInPanel,
        }
    });
    entries.push(if on_desktop {
        SpecEntry {
            id: "dock-wmenu-desktop",
            label_key: "widgets.menu.removeFromDesktop",
            separated: false,
            action: Action::RemoveFromDesktop,
        }
    } else {
        SpecEntry {
            id: "dock-wmenu-desktop",
            label_key: "widgets.desktop.place",
            separated: false,
            action: Action::PlaceOnDesktop,
        }
    });
    entries.push(SpecEntry {
        id: "dock-wmenu-remove",
        label_key: "widgets.menu.removeFromDock",
        separated: true,
        action: Action::RemoveFromDock,
    });
    entries
}

/// Maps a dock control to its owning widget kind for the well context menu.
pub fn widget_of(control: Control) -> Option<WidgetKind> {
    if control.is_media() {
        return Some(WidgetKind::Media);
    }
    match control {
        Control::Media => Some(WidgetKind::Media),
        Control::OpenApps => Some(WidgetKind::OpenApps),
        Control::Renewal => Some(WidgetKind::Subscriptions),
        Control::Running => Some(WidgetKind::RunningSets),
        Control::Focus | Control::FocusToggle | Control::FocusStop => Some(WidgetKind::Focus),
        Control::Discord => Some(WidgetKind::Discord),
        Control::Usage => Some(WidgetKind::AgentUsage),
        Control::Agents | Control::AgentsAllow | Control::AgentsDeny => Some(WidgetKind::Agents),
        Control::Games | Control::GamesDone => Some(WidgetKind::GameReminders),
        Control::Github | Control::GithubRerun => Some(WidgetKind::Github),
        Control::Status => Some(WidgetKind::ServiceStatus),
        Control::Actions | Control::Action(_) => Some(WidgetKind::ZunoActions),
        _ => None,
    }
}

impl Dock {
    pub(super) fn well_right_click(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let hit = self.hit(at);
        let Some(kind) = hit.and_then(widget_of) else {
            self.close_well_menu(cx);
            return;
        };
        let target = match hit {
            Some(Control::Action(i)) => self.action_key_id(i).map(crate::widgets::MenuTarget::ActionKey),
            _ => None,
        };
        self.open_well_menu(kind, target, f32::from(at.x), cx);
    }

    pub(super) fn open_well_menu(
        &mut self,
        kind: WidgetKind,
        target: Option<crate::widgets::MenuTarget>,
        anchor_x: f32,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        self.close_apps_preview(cx);
        self.close_holds(cx);
        self.actions_close(cx);
        self.hide_tooltip(cx);
        self.well_menu = Some(WellMenu { kind, target, anchor_x });
        cx.notify();
    }

    pub(super) fn close_well_menu(&mut self, cx: &mut Context<Self>) {
        if self.well_menu.take().is_some() {
            cx.notify();
        }
    }

    /// Renders the well context menu and returns `(element, hit_region)`.
    pub(super) fn render_well_menu(
        &mut self,
        bottom: f32,
        theme: &Theme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        if self.mode != Mode::Expanded {
            return None;
        }
        let menu = self.well_menu.clone()?;
        let kind = menu.kind;
        let config = &Store::of(cx).config;
        let present = config.widget_in_dock(kind);
        if !present {
            self.well_menu = None;
            return None;
        }
        let in_panel = config.widget_in_panel(kind);
        let on_desktop = config.widget_on_desktop(kind);
        let entries = build_entries(
            menu.target.as_ref().map(|target| target.label_key()),
            crate::hub::has_settings(kind),
            in_panel,
            on_desktop,
        );

        let separators = entries.iter().filter(|e| e.separated).count();
        let height = 2.0 * PAD + entries.len() as f32 * ROW_H + separators as f32 * SEP_H;
        let z = theme.tokens().ui_scale;
        let c = &theme.tokens().colors;
        let s = |v: f32| theme.px(v);
        let at = flyout::slot(menu.anchor_x, WIDTH * z, bottom, self.screen_width(window), z);
        let bounds = Bounds::new(at, size(px(WIDTH * z), px(height * z)));

        let mut items: Vec<AnyElement> = Vec::with_capacity(entries.len() + separators);
        for entry in entries {
            let label = t(cx, entry.label_key);
            if entry.separated {
                items.push(div().my(s(4.0)).h(px(1.0)).bg(hsla(c.stroke)).into_any_element());
            }
            let action = entry.action;
            items.push(
                div()
                    .id(entry.id)
                    .role(Role::MenuItem)
                    .aria_label(label.clone())
                    .h(s(ROW_H))
                    .px(s(10.0))
                    .flex()
                    .items_center()
                    .rounded(theme.radius_control())
                    .cursor_pointer()
                    .hover(|st| st.bg(hsla(c.subtle_hover)))
                    .text_size(theme.text_size(TextSize::Caption))
                    .text_color(hsla(c.text_primary))
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_ellipsis()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click({
                        let target = menu.target.clone();
                        cx.listener(move |this, _, _, cx| {
                            this.well_menu = None;
                            match action {
                                Action::EditTarget => {
                                    if let Some(target) = target.clone() {
                                        target.open(cx);
                                    }
                                }
                                Action::Settings => {
                                    cx.global::<Inputs>().send(Input::Hub(HubRequest::WidgetSettings(kind)));
                                }
                                Action::ShowInPanel => {
                                    crate::hub::edit(cx, |c| c.set_widget_panel(kind, true));
                                }
                                Action::RemoveFromPanel => {
                                    crate::hub::edit(cx, |c| c.set_widget_panel(kind, false));
                                }
                                Action::PlaceOnDesktop => {
                                    Desktop::add_to_desktop(kind, cx);
                                }
                                Action::RemoveFromDesktop => {
                                    Desktop::remove_from_desktop(kind, cx);
                                }
                                Action::RemoveFromDock => {
                                    crate::hub::edit(cx, |c| c.set_widget_dock(kind, false));
                                }
                            }
                            cx.notify();
                        })
                    })
                    .child(label)
                    .into_any_element(),
            );
        }

        let mut shadows = vec![theme.ring(c.card_stroke)];
        shadows.extend(theme.popup_shadows(4.0, 14.0, c.shadow_popup));
        let panel = div()
            .id("dock-well-menu")
            .role(Role::Menu)
            .absolute()
            .left(at.x)
            .top(at.y)
            .w(px(WIDTH * z))
            .flex()
            .flex_col()
            .p(s(PAD))
            .rounded(theme.radius_window())
            .bg(theme.gradient(&theme.tokens().gradients.popup))
            .shadow(shadows)
            .font_family(theme.font_family())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .when(true, |el| el.children(items));

        Some((panel.into_any_element(), flyout::card_region(bounds, bottom, z)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_widget_wells_including_fallbacks_and_action_keys() {
        assert_eq!(widget_of(Control::Media), Some(WidgetKind::Media));
        assert_eq!(widget_of(Control::OpenApps), Some(WidgetKind::OpenApps));
        assert_eq!(widget_of(Control::Renewal), Some(WidgetKind::Subscriptions));
        assert_eq!(widget_of(Control::Running), Some(WidgetKind::RunningSets));
        assert_eq!(widget_of(Control::Focus), Some(WidgetKind::Focus));
        assert_eq!(widget_of(Control::Discord), Some(WidgetKind::Discord));
        assert_eq!(widget_of(Control::Usage), Some(WidgetKind::AgentUsage));
        assert_eq!(widget_of(Control::Agents), Some(WidgetKind::Agents));
        assert_eq!(widget_of(Control::Games), Some(WidgetKind::GameReminders));
        assert_eq!(widget_of(Control::Github), Some(WidgetKind::Github));
        assert_eq!(widget_of(Control::Status), Some(WidgetKind::ServiceStatus));
        assert_eq!(widget_of(Control::Actions), Some(WidgetKind::ZunoActions));
        assert_eq!(widget_of(Control::Action(0)), Some(WidgetKind::ZunoActions));
        assert_eq!(widget_of(Control::Open), None);
        assert_eq!(widget_of(Control::Item(0)), None);
    }

    #[test]
    fn well_menu_entries_reflect_independent_surface_toggles() {
        let entries = build_entries(None, true, true, false);
        assert_eq!(
            entries.iter().map(|e| (e.action, e.separated)).collect::<Vec<_>>(),
            vec![
                (Action::Settings, false),
                (Action::RemoveFromPanel, false),
                (Action::PlaceOnDesktop, false),
                (Action::RemoveFromDock, true),
            ]
        );

        let entries = build_entries(Some("widgets.zunoActions.editKey"), false, false, true);
        assert_eq!(
            entries.iter().map(|e| (e.action, e.separated)).collect::<Vec<_>>(),
            vec![
                (Action::EditTarget, false),
                (Action::ShowInPanel, true),
                (Action::RemoveFromDesktop, false),
                (Action::RemoveFromDock, true),
            ]
        );
    }

    #[test]
    fn removing_from_dock_is_non_destructive() {
        use zuno_core::{
            config::Config,
            widgets::{DesktopWidget, WidgetSize},
        };
        let mut cfg = Config::default();
        cfg.set_widget_desktop(DesktopWidget {
            kind: WidgetKind::Subscriptions,
            display: "d".into(),
            x: 10.0,
            y: 10.0,
            size: WidgetSize::Medium,
            locked: false,
        });
        assert!(cfg.widget_in_panel(WidgetKind::Subscriptions));
        assert!(cfg.widget_in_dock(WidgetKind::Subscriptions));
        assert!(cfg.widget_on_desktop(WidgetKind::Subscriptions));

        assert!(cfg.set_widget_dock(WidgetKind::Subscriptions, false));
        assert!(!cfg.widget_in_dock(WidgetKind::Subscriptions));
        assert!(cfg.widget_in_panel(WidgetKind::Subscriptions), "panel stays on");
        assert!(cfg.widget_on_desktop(WidgetKind::Subscriptions), "desktop stays on");
        assert!(cfg.widget_entry(WidgetKind::Subscriptions), "saved data stays intact");
    }
}
