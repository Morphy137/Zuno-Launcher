//! Stand-in for Settings › Widgets › Music in a build without the `media` feature.

use zuno_shell::gpui::{AnyElement, Context, IntoElement as _, Window, div};

use super::Hub;

#[derive(Default)]
pub struct PageState {}

pub fn page(
    _: &mut Hub,
    _: fn(&mut Hub, &mut Window, &mut Context<Hub>),
    _: &mut Window,
    _: &mut Context<Hub>,
) -> AnyElement {
    div().into_any_element()
}
