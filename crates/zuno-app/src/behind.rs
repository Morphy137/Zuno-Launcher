//! The window material behind the dock and the desktop cards: the same recipe as the hub's, cut to
//! the shape each one draws. Windows' own backdrops fill a whole window, so when Zuno cannot
//! compose the material these surfaces are solid instead.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use zuno_core::{
    material::Source,
    tokens::{DurationToken, EasingToken, ResolvedTheme, Rgba},
};
use zuno_shell::{
    Surface,
    backdrop::{self, Cut, Effects, Glide, Look},
    gpui::Window,
};
use zuno_ui::motion::Transition;

/// Room for the last frame of a glide to be on screen.
const FRAME: Duration = Duration::from_millis(16);

pub struct Behind {
    surface: Surface,
    /// The material is on screen. Shared with the frame callback that lets go of it.
    composed: Rc<Cell<bool>>,
    shown: Option<(Look, Cut)>,
    /// A look Windows could not compose: not tried again on every frame.
    refused: Option<Look>,
    /// Something was drawn before, so a change of material glides.
    seen: bool,
    /// When a surface that turns solid has finished gliding there.
    solid_at: Option<Instant>,
    resting: bool,
}

impl Behind {
    pub fn new(surface: Surface) -> Self {
        Self {
            surface,
            composed: Rc::default(),
            shown: None,
            refused: None,
            seen: false,
            solid_at: None,
            resting: false,
        }
    }

    /// The material showed on the last frame.
    pub fn composed(&self) -> bool {
        self.composed.get()
    }

    /// Puts the material of `tokens` behind what the view draws in `cut`; call it on every render.
    /// `false`: the view paints its own `solid` surface (top, bottom).
    pub fn show(&mut self, tokens: &ResolvedTheme, solid: [Rgba; 2], cut: Cut, window: &mut Window) -> bool {
        let mut recipe = tokens.recipe.clone().filter(|_| backdrop::effects() == Effects::On);
        if let Some(recipe) = recipe.as_mut().filter(|r| r.source == Source::Nothing) {
            recipe.tint = solid;
        }
        let look = Look { recipe, solid, rounded: true };
        let glides = std::mem::replace(&mut self.seen, true);
        let transition = if glides {
            Transition::of(&tokens.motion, DurationToken::Normal, EasingToken::Standard)
        } else {
            Transition::INSTANT
        };
        if look.recipe.is_some() {
            self.solid_at = None;
        } else {
            if !self.composed() {
                return false;
            }
            // The material covers itself with the solid colours, then the view paints them again.
            let now = Instant::now();
            if now >= *self.solid_at.get_or_insert(now + transition.duration + FRAME) {
                self.let_go(window);
                return false;
            }
            window.request_animation_frame();
        }
        if self.refused.as_ref() == Some(&look) {
            return false;
        }
        let glide = Glide { duration: transition.duration, easing: transition.easing };
        let fresh = !self.composed();
        let composed = self.surface.show_material_in(&cut, &look, glide);
        self.composed.set(composed);
        if !composed {
            self.refused = Some(look);
            return false;
        }
        if fresh {
            self.surface.rest_material(self.resting);
        }
        self.shown = Some((look, cut));
        true
    }

    /// Nothing of the surface shows now.
    pub fn hide(&mut self) {
        if let Some((look, cut)) = self.shown.as_mut().filter(|(_, cut)| self.composed.get() && cut.opacity > 0.0) {
            cut.opacity = 0.0;
            self.surface.show_material_in(cut, look, Glide::INSTANT);
        }
    }

    /// Holds a moving background while other windows cover the surface.
    pub fn rest(&mut self, resting: bool) {
        self.resting = resting;
        self.surface.rest_material(resting);
    }

    fn let_go(&mut self, window: &mut Window) {
        self.composed.set(false);
        self.shown = None;
        self.solid_at = None;
        // Once the frame with the view's own surface is on screen.
        let (surface, composed) = (self.surface.clone(), self.composed.clone());
        window.on_next_frame(move |window, _| {
            window.on_next_frame(move |_, _| {
                if !composed.get() {
                    surface.remove_material();
                }
            });
        });
        window.request_animation_frame();
    }
}
