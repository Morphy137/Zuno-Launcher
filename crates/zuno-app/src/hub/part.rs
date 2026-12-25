//! Parts of the hub that draw on their own: each one keeps what it drew until the hub, its data or
//! something in it asks for another frame, so what moves in one does not draw the others again.

use std::time::{Duration, Instant};

use zuno_shell::gpui::{
    AnyElement, AppContext as _, Context, ElementId, Entity, IntoElement, ParentElement as _, Render, StyleRefinement,
    Styled as _, WeakEntity, Window, div,
};
use zuno_ui::motion;

use super::{Hub, ui::NavTargets};

/// After this long without input nobody follows a transition closely.
const UNATTENDED: Duration = Duration::from_secs(2);

type Draw = Box<dyn Fn(&mut Hub, &mut Window, &mut Context<Hub>) -> AnyElement>;

pub struct Part {
    hub: WeakEntity<Hub>,
    draw: Draw,
    /// What the arrow keys can reach in it.
    pub nav: Vec<ElementId>,
}

impl Part {
    pub fn new(cx: &mut Context<Hub>) -> Entity<Self> {
        let hub = cx.entity().downgrade();
        cx.new(|_| Self { hub, draw: Box::new(|_, _, _| div().into_any_element()), nav: Vec::new() })
    }

    /// `part` as an element of `style`'s size, drawn with `draw` when it has to.
    pub fn element(
        part: &Entity<Self>,
        style: StyleRefinement,
        draw: impl Fn(&mut Hub, &mut Window, &mut Context<Hub>) -> AnyElement + 'static,
        cx: &mut Context<Hub>,
    ) -> AnyElement {
        part.update(cx, |part, _| part.draw = Box::new(draw));
        part.clone().cached(style).into_any_element()
    }
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let before = cx.default_global::<NavTargets>().0.len();
        let content = self.hub.update(cx, |hub, cx| {
            let calm = hub.motion.touched.is_none_or(|at| at.elapsed() > UNATTENDED);
            motion::set_calm(calm, cx);
            let content = (self.draw)(hub, window, cx);
            motion::set_calm(false, cx);
            content
        });
        self.nav = cx.default_global::<NavTargets>().0.split_off(before);
        div().size_full().children(content.ok())
    }
}

/// Something the user did just now.
pub fn touch(hub: &mut Hub) {
    hub.motion.touched = Some(Instant::now());
}
