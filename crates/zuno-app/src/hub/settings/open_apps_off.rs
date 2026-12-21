//! Open apps left out of the build: no settings page.

use zuno_shell::gpui::{AnyElement, Context, Window};

use super::Hub;

#[derive(Default)]
pub struct PageUi;

pub fn page(_: &mut Hub, _: &mut Window, _: &mut Context<Hub>) -> Vec<AnyElement> {
    Vec::new()
}
