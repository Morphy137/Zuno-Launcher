//! The components. Each one matches the design of its counterpart in the former Svelte UI (named
//! in its docs; look, hover/press/focus states, keyboard behaviour) and sets its accessibility
//! role and label.
//!
//! Interactive components are `RenderOnce` values with an id: their pointer, focus and motion
//! state lives in GPUI keyed state under that id, so keep ids stable and unique per view.
//! Overlays (menu, dropdown list, popover, dialog) take an `open` flag and must keep being
//! rendered while closed so they can play their exit.

mod app_icon;
mod badge;
mod button;
mod card;
mod color_picker;
mod dialog;
mod dropdown;
mod glyph;
mod hotkey_card;
mod info_bar;
mod menu;
mod page_header;
mod popover;
mod preview_card;
mod scroll;
mod search;
mod section;
mod setting_card;
mod slider;
mod swatch;
mod theme_card;
mod tick;
mod tile;
mod titlebar;
mod toggle;
mod tooltip;

use std::rc::Rc;

use zuno_shell::gpui::{App, Window};

pub use app_icon::{AppIcon, ItemKind};
pub use badge::Badge;
pub use button::{Button, ButtonVariant};
pub use card::WidgetCard;
pub use color_picker::ColorPicker;
pub use dialog::Dialog;
pub use dropdown::Dropdown;
pub use glyph::Glyph;
pub use hotkey_card::HotkeyCard;
pub use info_bar::InfoBar;
pub use menu::{ContextMenu, MenuEntry, just_dismissed};
pub use page_header::PageHeader;
pub use popover::Popover;
pub use preview_card::PreviewCard;
pub use scroll::{ScrollArea, soft_end};
pub use search::SearchInput;
pub use section::Section;
pub use setting_card::SettingCard;
pub use slider::Slider;
pub use swatch::{Swatch, SwatchStyle};
pub use theme_card::ThemeCard;
pub use tick::Tick;
pub use tile::{ContextHandler, Tile, TileStatus};
pub use titlebar::{TITLE_BAR_HEIGHT, TitleBar};
pub use toggle::Toggle;
pub use tooltip::{Label, Tooltip};

/// A component callback.
pub type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
