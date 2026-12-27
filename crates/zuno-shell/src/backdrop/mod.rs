//! The material of Zuno's surfaces, composed by Windows behind GPUI's own drawing: the whole hub
//! window, or a [`Cut`] of a window that also draws other things (the dock, a desktop card).
//!
//! A window has two composition slots; GPUI uses the upper one (`patches/gpui-pre-d3d11-topmost.patch`)
//! and this layer the lower one, with the public Windows.UI.Composition API of Windows 11: a live
//! backdrop with Zuno's own blur, saturation, tint and light (`zuno_core::material::Recipe`).
//! DWM draws it: moving the light, fading and gliding never redraw a GPUI frame, and with nothing
//! moving there is nothing to do. The background's own slow motion runs there too ([`wander`]).

mod effect;
mod outline;
mod support;
mod wander;

use std::{
    cell::RefCell,
    collections::HashMap,
    time::{Duration, Instant},
};

use windows::{
    Foundation::TimeSpan,
    System::DispatcherQueueController,
    UI::{
        Color,
        Composition::{
            CompositionBackdropBrush, CompositionColorGradientStop, CompositionEasingFunction, CompositionEffectBrush,
            CompositionGradientBrush, CompositionLinearGradientBrush, CompositionMappingMode, CompositionObject,
            CompositionPathGeometry, CompositionRadialGradientBrush, CompositionRoundedRectangleGeometry,
            CompositionSpriteShape, Compositor, ContainerVisual, Desktop::DesktopWindowTarget, KeyFrameAnimation,
            RectangleClip, ShapeVisual, SpriteVisual, Visual,
        },
    },
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient},
        System::WinRT::{
            Composition::ICompositorDesktopInterop, CreateDispatcherQueueController, DQTAT_COM_NONE,
            DQTYPE_THREAD_CURRENT, DispatcherQueueOptions,
        },
        UI::{
            Controls::WM_MOUSELEAVE,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                GetClientRect, GetForegroundWindow, GetWindowRect, IsZoomed, WM_ACTIVATE, WM_DPICHANGED, WM_MOUSEMOVE,
                WM_NCDESTROY, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_WINDOWPOSCHANGED,
            },
        },
    },
    core::{HSTRING, Interface as _, Result},
};
use windows_numerics::{Vector2, Vector3};
use zuno_core::{
    material::{Recipe, Source},
    tokens::{CubicBezier, Rgba},
};

use crate::win;
pub use support::{Effects, effects, effects_changed};

/// How long a change of material takes.
#[derive(Clone, Copy, Debug)]
pub struct Glide {
    pub duration: Duration,
    pub easing: CubicBezier,
}

impl Glide {
    pub const INSTANT: Self = Self { duration: Duration::ZERO, easing: CubicBezier::LINEAR };
    /// The pointer's light coming on or going out.
    const LIGHT: Self = Self { duration: Duration::from_millis(140), easing: CubicBezier::new(0.2, 0.7, 0.3, 1.0) };
}

/// What to show.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    /// `None` shows the solid colors.
    pub recipe: Option<Recipe>,
    /// The theme's opaque window, top and bottom.
    pub solid: [Rgba; 2],
    /// Windows rounds the window's corners.
    pub rounded: bool,
}

/// The part of a window that is made of the material, logical client px. The rest stays clear.
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// Left, top, width and height of the body.
    pub bounds: [f32; 4],
    /// Room under the body for what hangs from it now and then; the light stays on the body.
    pub below: f32,
    /// Radius of its corners.
    pub radius: f32,
    /// Closed outlines that together make the shape, the dock's; empty for a rounded rectangle.
    /// Such a shape hangs from the screen's edge or draws its own rim.
    pub outlines: Vec<Vec<(f32, f32)>>,
    /// Width of the shoulders inside `bounds`, left and right of the body.
    pub shoulder: f32,
    /// How much the material shows.
    pub opacity: f32,
}

const SUBCLASS_ID: usize = 0x5A56;
/// Radius of the light that follows the pointer, and of its glint on the rim, logical px.
const LIGHT_RADIUS: f32 = 190.0;
/// The light moves in steps this far apart: every frame Windows draws here blurs everything behind
/// again, and a glow this soft looks the same at a fraction of them.
const FOLLOW_EVERY: Duration = Duration::from_millis(32);
/// Strokes that make the bevel.
const BEVEL: usize = 5;
/// Windows 11 rounds windows by 8 logical px.
const CORNER: f32 = 8.0;
/// Place and size of Aurora's clouds, in window sizes: centre x, centre y, width, height.
const CLOUDS: [[f32; 4]; 3] = [[0.16, 0.10, 1.15, 1.05], [0.98, 0.34, 1.05, 1.15], [0.42, 1.06, 1.30, 0.95]];
/// The same for the lights of a moving background.
const DRIFT: [[f32; 4]; 2] = [[0.24, 0.22, 0.95, 1.10], [0.78, 0.80, 0.90, 1.05]];

thread_local! {
    static LAYERS: RefCell<HashMap<isize, Layer>> = RefCell::new(HashMap::new());
    /// The compositor needs a dispatcher queue on its thread; GPUI's message loop runs it.
    static QUEUE: RefCell<Option<DispatcherQueueController>> = const { RefCell::new(None) };
}

/// Shows `look` behind the window's content, gliding from the one before. `false` when Windows
/// cannot compose it: the caller then paints its own background.
pub(crate) fn show(hwnd: HWND, look: &Look, cut: Option<&Cut>, glide: Glide) -> bool {
    LAYERS.with(|layers| {
        let mut layers = layers.borrow_mut();
        let key = hwnd.0 as isize;
        let fresh = !layers.contains_key(&key);
        if fresh {
            let Some(layer) = Layer::new(hwnd, look, cut).inspect_err(|e| eprintln!("window material: {e}")).ok()
            else {
                return false;
            };
            layers.insert(key, layer);
            unsafe {
                let _ = SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0);
            }
        }
        let Some(layer) = layers.get_mut(&key) else { return false };
        let shown = if fresh || layer.look != *look || cut.is_none() {
            layer.look = look.clone();
            layer.cut = cut.cloned();
            if fresh { layer.uncover(glide) } else { layer.apply(glide) }
        } else {
            layer.recut(cut)
        };
        let shown = shown.inspect_err(|e| eprintln!("window material: {e}")).is_ok();
        if !shown {
            layers.remove(&key);
        }
        shown
    })
}

/// Holds the background's own motion while nobody can see it.
pub(crate) fn rest(hwnd: HWND, resting: bool) {
    LAYERS.with(|layers| {
        if let Some(layer) = layers.borrow_mut().get_mut(&(hwnd.0 as isize))
            && layer.resting != resting
        {
            layer.resting = resting;
            if let Err(e) = layer.wander() {
                eprintln!("window material: {e}");
            }
        }
    })
}

/// Drops the layer and everything Windows keeps for it.
pub(crate) fn remove(hwnd: HWND) {
    let layer = LAYERS.with(|layers| layers.borrow_mut().remove(&(hwnd.0 as isize)));
    if layer.is_some() {
        unsafe {
            let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
        }
    }
}

fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

fn color(c: Rgba) -> Color {
    Color { A: c.a, R: c.r, G: c.g, B: c.b }
}

fn clear(c: Rgba) -> Rgba {
    Rgba { a: 0, ..c }
}

/// A sprite over the whole window with a gradient, and the gradient's stops.
struct Painted {
    visual: SpriteVisual,
    stops: Vec<CompositionColorGradientStop>,
}

struct Rim {
    visual: ShapeVisual,
    geometry: CompositionRoundedRectangleGeometry,
    shapes: [CompositionSpriteShape; 2],
    edge: CompositionLinearGradientBrush,
    edge_stops: Vec<CompositionColorGradientStop>,
    /// The lens band lit like a bevel: bright towards the light, and again on the far corner.
    /// Strokes of growing width from the edge inwards, so that together they fade into the glass.
    bevel: Vec<(CompositionSpriteShape, CompositionRoundedRectangleGeometry)>,
    bevel_brush: CompositionLinearGradientBrush,
    bevel_stops: Vec<CompositionColorGradientStop>,
    glint: CompositionRadialGradientBrush,
    glint_stops: Vec<CompositionColorGradientStop>,
}

/// The visuals, from the back to the front as listed.
struct Layer {
    hwnd: HWND,
    look: Look,
    compositor: Compositor,
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    /// The clip of a [`Cut`], by its kind.
    corners: RectangleClip,
    path: CompositionPathGeometry,
    /// What is behind, barely blurred: strips along the edges (left, top, right, bottom), because
    /// Windows blurs a visual's whole area again on every frame it draws there.
    lens: [SpriteVisual; 4],
    lens_effect: CompositionEffectBrush,
    behind: SpriteVisual,
    behind_effect: CompositionEffectBrush,
    behind_clip: RectangleClip,
    /// Above `behind`, whose backdrop would otherwise include it.
    wallpaper: SpriteVisual,
    wallpaper_effect: Option<CompositionEffectBrush>,
    tint: Painted,
    /// Faint lights that only a moving background has.
    drift: Vec<Painted>,
    clouds: Vec<Painted>,
    sheen: Painted,
    sheen_brush: CompositionRadialGradientBrush,
    light: Painted,
    rim: Rim,
    solid: Painted,
    /// The window is in use; an inactive one shows the solid look, as Windows' own materials do.
    active: bool,
    /// Only this part of the window; such windows are never active and always show the material.
    cut: Option<Cut>,
    /// The scale the cut was last laid out at.
    cut_scale: f32,
    /// Nobody can see it.
    resting: bool,
    /// The background is moving.
    wandering: bool,
    /// Size of the material, physical px.
    size: (f32, f32),
    pointer: Option<(f32, f32)>,
    /// When the light last set off after the pointer.
    followed: Instant,
}

impl Layer {
    fn new(hwnd: HWND, look: &Look, cut: Option<&Cut>) -> Result<Self> {
        QUEUE.with(|queue| {
            let mut queue = queue.borrow_mut();
            if queue.is_none() {
                let options = DispatcherQueueOptions {
                    dwSize: size_of::<DispatcherQueueOptions>() as u32,
                    threadType: DQTYPE_THREAD_CURRENT,
                    apartmentType: DQTAT_COM_NONE,
                };
                // Fails when the thread already has one, which serves as well.
                *queue = unsafe { CreateDispatcherQueueController(options) }.ok();
            }
        });
        let c = Compositor::new()?;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, false) }?;
        let root = c.CreateContainerVisual()?;
        let (corners, path) = (c.CreateRectangleClip()?, c.CreatePathGeometry()?);
        match cut {
            None => root.SetRelativeSizeAdjustment(v2(1.0, 1.0))?,
            Some(cut) if cut.outlines.is_empty() => root.SetClip(&corners)?,
            Some(_) => root.SetClip(&c.CreateGeometricClipWithGeometry(&path)?)?,
        }
        target.SetRoot(&root)?;

        let factory = effect::blur_and_saturation(&c)?;
        let filtered = |backdrop: &CompositionBackdropBrush| -> Result<CompositionEffectBrush> {
            let brush = factory.CreateBrush()?;
            brush.SetSourceParameter(&effect::SOURCE.into(), backdrop)?;
            Ok(brush)
        };
        let lens_effect = filtered(&c.CreateBackdropBrush()?)?;
        let behind_effect = filtered(&c.CreateBackdropBrush()?)?;
        // Windows may have no wallpaper to give (a solid desktop color, a remote session).
        let wallpaper_effect =
            c.TryCreateBlurredWallpaperBackdropBrush().and_then(|wallpaper| filtered(&wallpaper)).ok();
        let strip = || {
            let strip = c.CreateSpriteVisual()?;
            strip.SetBrush(&lens_effect)?;
            root.Children()?.InsertAtTop(&strip)?;
            Ok::<_, windows::core::Error>(strip)
        };
        let lens = [strip()?, strip()?, strip()?, strip()?];
        let behind = sprite(&c, &root)?;
        behind.SetBrush(&behind_effect)?;
        let behind_clip = c.CreateRectangleClip()?;
        behind.SetClip(&behind_clip)?;
        let wallpaper = sprite(&c, &root)?;
        if let Some(brush) = &wallpaper_effect {
            wallpaper.SetBrush(brush)?;
        }

        let tint = vertical(&c, &root)?;
        let glows = |places: &[[f32; 4]]| -> Result<Vec<Painted>> {
            let place = |&[x, y, width, height]: &[f32; 4]| {
                let glow = radial(&c, &root, &[0.0, 0.45, 1.0])?.0;
                glow.visual.SetRelativeSizeAdjustment(v2(width, height))?;
                glow.visual.SetRelativeOffsetAdjustment(v3(x - width / 2.0, y - height / 2.0))?;
                Ok(glow)
            };
            places.iter().map(place).collect()
        };
        let drift = glows(&DRIFT)?;
        let clouds = glows(&CLOUDS)?;
        let (sheen, sheen_brush) = radial(&c, &root, &[0.0, 1.0])?;
        sheen_brush.SetEllipseRadius(v2(0.75, 0.42))?;
        let (light, _) = radial(&c, &root, &[0.0, 0.35, 1.0])?;
        light.visual.SetRelativeSizeAdjustment(v2(0.0, 0.0))?;
        light.visual.SetAnchorPoint(v2(0.5, 0.5))?;
        light.visual.SetOpacity(0.0)?;
        let rim = Rim::new(&c, &root)?;
        let solid = vertical(&c, &root)?;

        Ok(Self {
            hwnd,
            look: look.clone(),
            compositor: c,
            _target: target,
            root,
            corners,
            path,
            lens,
            lens_effect,
            behind,
            behind_effect,
            behind_clip,
            wallpaper,
            wallpaper_effect,
            tint,
            drift,
            clouds,
            sheen,
            sheen_brush,
            light,
            rim,
            solid,
            active: unsafe { GetForegroundWindow() } == hwnd,
            cut: cut.cloned(),
            cut_scale: 0.0,
            resting: false,
            wandering: false,
            size: (0.0, 0.0),
            pointer: None,
            followed: Instant::now(),
        })
    }

    fn scale(&self) -> f32 {
        win::scale(self.hwnd)
    }

    /// Whether the material itself shows, rather than the solid look.
    fn lively(&self) -> bool {
        (self.active || self.cut.is_some()) && self.look.recipe.is_some()
    }

    /// Starts or stops the background's own motion.
    fn wander(&mut self) -> Result<()> {
        let seen = !self.resting && self.cut.as_ref().is_none_or(|cut| cut.opacity > 0.0);
        let on = seen && self.lively() && self.look.recipe.as_ref().is_some_and(|r| r.moving);
        if std::mem::replace(&mut self.wandering, on) == on {
            return Ok(());
        }
        let glows = self.drift.iter().zip(&DRIFT).chain(self.clouds.iter().zip(&CLOUDS));
        for ((glow, &[x, y, width, height]), way) in glows.zip(&wander::WAYS) {
            let home = v3(x - width / 2.0, y - height / 2.0);
            if on {
                wander::start(&self.compositor, &glow.visual, home, way)?;
            } else {
                wander::stop(&self.compositor, &glow.visual, home)?;
            }
        }
        Ok(())
    }

    /// Follows the shape of the surface, frame by frame while it moves.
    fn recut(&mut self, cut: Option<&Cut>) -> Result<()> {
        let scale = self.scale();
        if self.cut.as_ref() == cut && self.cut_scale == scale {
            return Ok(());
        }
        self.cut = cut.cloned();
        self.resize()?;
        self.outline(&Motion::new(&self.compositor, Glide::INSTANT)?)?;
        self.follow_position()?;
        self.wander()
    }

    /// A new layer starts as the solid window that was showing, with the material ready under it.
    fn uncover(&mut self, glide: Glide) -> Result<()> {
        for (stop, &solid) in self.solid.stops.iter().zip(&self.look.solid) {
            stop.SetColor(color(solid))?;
        }
        self.solid.visual.SetOpacity(1.0)?;
        self.dress(Glide::INSTANT)?;
        self.cover(glide)
    }

    /// Glides every visual to the current look.
    fn apply(&mut self, glide: Glide) -> Result<()> {
        self.dress(glide)?;
        self.cover(glide)
    }

    /// Shows or hides the solid look over the material.
    fn cover(&self, glide: Glide) -> Result<()> {
        let m = Motion::new(&self.compositor, glide)?;
        m.colors(&self.solid.stops, &self.look.solid)?;
        m.scalar(&self.solid.visual, "Opacity", f32::from(u8::from(!self.lively())))
    }

    fn dress(&mut self, glide: Glide) -> Result<()> {
        self.resize()?;
        let m = Motion::new(&self.compositor, glide)?;
        let lively = self.lively();
        let scale = self.scale();
        if let Some(r) = self.look.recipe.clone() {
            let from_wallpaper = r.source == Source::Wallpaper && self.wallpaper_effect.is_some();
            m.scalar(&self.behind_effect, effect::BLUR, (r.blur * scale).max(0.01))?;
            m.scalar(&self.behind_effect, effect::SATURATION, r.saturation)?;
            m.scalar(&self.lens_effect, effect::BLUR, (r.blur * 0.12 * scale).max(0.01))?;
            m.scalar(&self.lens_effect, effect::SATURATION, r.saturation)?;
            if let Some(brush) = &self.wallpaper_effect {
                m.scalar(brush, effect::BLUR, 0.01)?;
                m.scalar(brush, effect::SATURATION, r.saturation)?;
            }
            m.scalar(&self.wallpaper, "Opacity", f32::from(u8::from(from_wallpaper)))?;
            // Hidden layers cost nothing: Windows skips the blur nobody would see.
            let from_behind = r.source == Source::Behind || (r.source == Source::Wallpaper && !from_wallpaper);
            m.visible(&self.behind, lively && from_behind)?;
            for strip in &self.lens {
                m.visible(strip, lively && from_behind && r.lens > 0.0)?;
            }
            m.visible(&self.wallpaper, lively && from_wallpaper)?;
            m.colors(&self.tint.stops, &r.tint)?;
            for (glow, &color) in self.drift.iter().zip(&r.drift).chain(self.clouds.iter().zip(&r.wash)) {
                m.colors(&glow.stops, &[color, color.with_opacity(0.55), clear(color)])?;
                m.visible(&glow.visual, lively && color.a > 0)?;
            }
            m.colors(&self.sheen.stops, &[r.sheen, clear(r.sheen)])?;
            m.visible(&self.sheen.visual, lively && r.sheen.a > 0)?;
            m.colors(&self.light.stops, &[r.light, r.light.with_opacity(0.5), clear(r.light)])?;
            m.visible(&self.light.visual, lively && r.light.a > 0)?;
            let (edge, rim) = (|share: f32| r.rim.with_opacity(share), &self.rim);
            m.colors(&rim.edge_stops, &[edge(0.95), edge(0.28), edge(0.16), edge(0.55)])?;
            m.colors(&rim.bevel_stops, &[edge(0.11), edge(0.03), edge(0.015), edge(0.07)])?;
            m.colors(&rim.glint_stops, &[edge(1.0), clear(r.rim)])?;
            m.visible(&rim.visual, lively && r.rim.a > 0)?;
        } else {
            let lights = [&self.behind, &self.wallpaper, &self.sheen.visual, &self.light.visual];
            for visual in self.lens.iter().chain(lights) {
                m.visible(visual, false)?;
            }
            for glow in self.drift.iter().chain(&self.clouds) {
                m.visible(&glow.visual, false)?;
            }
            m.visible(&self.rim.visual, false)?;
        }
        self.outline(&m)?;
        self.follow_position()?;
        if !lively {
            self.pointer_moved(None)?;
        }
        self.wander()
    }

    fn resize(&mut self) -> Result<()> {
        let Some(cut) = &self.cut else {
            let mut client = RECT::default();
            unsafe { GetClientRect(self.hwnd, &mut client) }?;
            self.size = (client.right as f32, client.bottom as f32);
            return Ok(());
        };
        let scale = self.scale();
        // On whole pixels, where GPUI puts the edges it draws.
        let edge = |v: f32| (v * scale).round();
        let [x, y, width, height] = cut.bounds;
        let (left, top) = (edge(x), edge(y));
        self.size = ((edge(x + width) - left).max(0.0), (edge(y + height) - top).max(0.0));
        self.cut_scale = scale;
        self.root.SetOffset(v3(left, top))?;
        self.root.SetSize(v2(self.size.0, self.size.1 + edge(cut.below)))?;
        self.root.SetOpacity(cut.opacity)?;
        self.root.SetIsVisible(cut.opacity > 0.0)?;
        if cut.outlines.is_empty() {
            let radius = v2(cut.radius * scale, cut.radius * scale);
            self.corners.SetRight(self.size.0)?;
            self.corners.SetBottom(self.size.1)?;
            self.corners.SetTopLeftRadius(radius)?;
            self.corners.SetTopRightRadius(radius)?;
            self.corners.SetBottomLeftRadius(radius)?;
            self.corners.SetBottomRightRadius(radius)
        } else {
            self.path.SetPath(&outline::path(&cut.outlines, |(x, y)| (x * scale - left, y * scale - top))?)
        }
    }

    /// The parts that need the window's size in pixels: the lens and the rim.
    fn outline(&self, m: &Motion) -> Result<()> {
        let (width, height) = self.size;
        let scale = self.scale();
        let corner = match &self.cut {
            Some(cut) => cut.radius * scale,
            None if !self.look.rounded || unsafe { IsZoomed(self.hwnd) }.as_bool() => 0.0,
            None => CORNER * scale,
        };
        // A shape with its own outline has no upper edge to light, and its shoulders are all edge.
        let shaped = self.cut.as_ref().is_some_and(|cut| !cut.outlines.is_empty());
        let below = self.cut.as_ref().map_or(0.0, |cut| (cut.below * scale).round());
        let side = self.cut.as_ref().map_or(0.0, |cut| cut.shoulder * scale);
        let lens = self.look.recipe.as_ref().map_or(0.0, |r| r.lens) * scale;
        m.scalar(&self.behind_clip, "Left", side + lens)?;
        m.scalar(&self.behind_clip, "Top", if shaped { -2.0 * corner } else { lens })?;
        m.scalar(&self.behind_clip, "Right", width - side - lens)?;
        m.scalar(&self.behind_clip, "Bottom", if lens > 0.0 { height - lens } else { height + below })?;
        let inner = v2((corner * 1.5).max(0.0), (corner * 1.5).max(0.0));
        let inner = if lens > 0.0 { inner } else { v2(0.0, 0.0) };
        self.behind_clip.SetTopLeftRadius(inner)?;
        self.behind_clip.SetTopRightRadius(inner)?;
        self.behind_clip.SetBottomLeftRadius(inner)?;
        self.behind_clip.SetBottomRightRadius(inner)?;

        // Up to where the rounded corners of the centre end.
        let depth = lens + corner * 1.5;
        let (above, beside) = (if shaped { 0.0 } else { depth }, side + depth);
        let tall = (height - above - depth).max(0.0);
        let strips = [
            (0.0, above, beside, tall),
            (0.0, 0.0, width, above),
            (width - beside, above, beside, tall),
            (0.0, height - depth, width, depth + below),
        ];
        for (strip, (x, y, w, h)) in self.lens.iter().zip(strips) {
            strip.SetOffset(v3(x, y))?;
            strip.SetSize(v2(w, h))?;
        }

        let line = scale.round().max(1.0);
        self.rim.visual.SetSize(v2(width, height + below))?;
        if shaped {
            // Half of each stroke falls outside the clip. The rim itself is drawn by the view.
            for (step, (shape, _)) in self.rim.bevel.iter().enumerate() {
                shape.SetGeometry(&self.path)?;
                shape.SetStrokeThickness(lens * 3.0 * (step + 1) as f32 / BEVEL as f32)?;
            }
            for shape in &self.rim.shapes {
                shape.SetGeometry(&self.path)?;
            }
            self.rim.shapes[0].SetStrokeThickness(0.0)?;
            return self.reach(scale);
        }
        self.rim.geometry.SetOffset(v2(line / 2.0, line / 2.0))?;
        self.rim.geometry.SetSize(v2(width - line, height - line))?;
        self.rim.geometry.SetCornerRadius(v2((corner - line / 2.0).max(0.0), (corner - line / 2.0).max(0.0)))?;
        for (step, (shape, geometry)) in self.rim.bevel.iter().enumerate() {
            let band = lens * 1.5 * (step + 1) as f32 / BEVEL as f32;
            let turn = (corner - band / 2.0).max(0.0);
            geometry.SetOffset(v2(band / 2.0, band / 2.0))?;
            geometry.SetSize(v2(width - band, height - band))?;
            geometry.SetCornerRadius(v2(turn, turn))?;
            shape.SetStrokeThickness(band)?;
        }
        for (shape, thickness) in self.rim.shapes.iter().zip([line, line * 1.5]) {
            shape.SetStrokeThickness(thickness)?;
        }
        self.reach(scale)
    }

    /// How far the pointer's light goes.
    fn reach(&self, scale: f32) -> Result<()> {
        let radius = LIGHT_RADIUS * scale;
        self.rim.glint.SetEllipseRadius(v2(radius, radius))?;
        self.light.visual.SetSize(v2(radius * 2.0, radius * 2.0))
    }

    /// The light over the glass hangs from the top centre of the screen, so moving the window
    /// changes where it falls and how its edges shine.
    fn follow_position(&self) -> Result<()> {
        if self.look.recipe.as_ref().is_none_or(|r| r.rim.a == 0) {
            return Ok(());
        }
        let (mut window, mut info) =
            (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        unsafe {
            GetWindowRect(self.hwnd, &mut window)?;
            GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut info).ok()?;
        }
        let screen = info.rcMonitor;
        let x = light_from((window.left as f32, window.right as f32), (screen.left as f32 + screen.right as f32) / 2.0);
        self.sheen_brush.SetEllipseCenter(v2(x, -0.08))?;
        for brush in [&self.rim.edge, &self.rim.bevel_brush] {
            brush.SetStartPoint(v2(x, 0.0))?;
            brush.SetEndPoint(v2(1.0 - x, 1.0))?;
        }
        Ok(())
    }

    /// Follows the pointer (client px), or lets the light go out.
    fn pointer_moved(&mut self, at: Option<(f32, f32)>) -> Result<()> {
        if self.pointer == at {
            return Ok(());
        }
        if at.is_some() && self.pointer.is_some() && self.followed.elapsed() < FOLLOW_EVERY {
            return Ok(());
        }
        self.followed = Instant::now();
        let Some(r) = &self.look.recipe else { return Ok(()) };
        let before = std::mem::replace(&mut self.pointer, at);
        if r.light.a == 0 {
            return Ok(());
        }
        if let Some((x, y)) = at {
            self.light.visual.SetOffset(v3(x, y))?;
            // Away from the edges it lights nothing, and moving it would redraw the whole window.
            let near =
                |(x, y): (f32, f32)| x.min(y).min(self.size.0 - x).min(self.size.1 - y) < LIGHT_RADIUS * self.scale();
            if near((x, y)) || before.is_none_or(near) {
                self.rim.glint.SetEllipseCenter(v2(x, y))?;
            }
        }
        if before.is_none() || at.is_none() {
            let m = Motion::new(&self.compositor, Glide::LIGHT)?;
            let lit = f32::from(u8::from(at.is_some()));
            m.scalar(&self.light.visual, "Opacity", lit)?;
            m.scalar(&self.rim.shapes[1], "StrokeThickness", self.scale().round().max(1.0) * 1.5 * lit)?;
        }
        Ok(())
    }

    fn message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM, glide: Glide) -> Result<()> {
        let at = || (f32::from(lparam.0 as i16), f32::from((lparam.0 >> 16) as i16));
        let origin = self.cut.as_ref().map_or((0.0, 0.0), |cut| {
            ((cut.bounds[0] * self.cut_scale).round(), (cut.bounds[1] * self.cut_scale).round())
        });
        let inside = |(x, y): (f32, f32)| (x - origin.0, y - origin.1);
        match msg {
            WM_ACTIVATE => {
                let active = wparam.0 & 0xFFFF != 0;
                if active != self.active && self.cut.is_none() {
                    self.active = active;
                    self.apply(glide)?;
                }
            }
            WM_WINDOWPOSCHANGED if self.cut.is_some() => self.follow_position()?,
            // The view lays its shape out again for the new scale.
            WM_DPICHANGED if self.cut.is_some() => {}
            WM_WINDOWPOSCHANGED => {
                let before = self.size;
                self.resize()?;
                if self.size != before {
                    self.outline(&Motion::new(&self.compositor, Glide::INSTANT)?)?;
                }
                self.follow_position()?;
            }
            WM_DPICHANGED => self.apply(Glide::INSTANT)?,
            WM_MOUSEMOVE if self.lively() => self.pointer_moved(Some(inside(at())))?,
            WM_NCMOUSEMOVE if self.lively() => {
                let (x, y) = at();
                let mut point = POINT { x: x as i32, y: y as i32 };
                unsafe { ScreenToClient(self.hwnd, &mut point) }.ok()?;
                self.pointer_moved(Some(inside((point.x as f32, point.y as f32))))?;
            }
            WM_MOUSELEAVE | WM_NCMOUSELEAVE => self.pointer_moved(None)?,
            _ => {}
        }
        Ok(())
    }
}

/// Where along the window (0 left, 1 right) light from the screen's centre falls, kept inside it.
fn light_from((left, right): (f32, f32), source: f32) -> f32 {
    ((source - left) / (right - left).max(1.0)).clamp(0.12, 0.88)
}

/// Starts the animations of one change. Zero-length ones still go through the compositor, so a
/// value never competes with an animation that is running.
struct Motion {
    compositor: Compositor,
    easing: CompositionEasingFunction,
    duration: TimeSpan,
}

impl Motion {
    fn new(compositor: &Compositor, glide: Glide) -> Result<Self> {
        let CubicBezier { x1, y1, x2, y2 } = glide.easing;
        let easing = compositor.CreateCubicBezierEasingFunction(v2(x1, y1), v2(x2, y2))?.cast()?;
        // The compositor takes nothing under a millisecond.
        let duration = glide.duration.max(Duration::from_millis(1));
        Ok(Self { compositor: compositor.clone(), easing, duration: duration.into() })
    }

    fn start(&self, on: &CompositionObject, name: &str, animation: &KeyFrameAnimation) -> Result<()> {
        animation.SetDuration(self.duration)?;
        on.StartAnimation(&HSTRING::from(name), animation)
    }

    fn scalar(&self, on: &impl windows::core::Interface, name: &str, to: f32) -> Result<()> {
        let animation = self.compositor.CreateScalarKeyFrameAnimation()?;
        animation.InsertKeyFrameWithEasingFunction(1.0, to, &self.easing)?;
        self.start(&on.cast()?, name, &animation.cast()?)
    }

    fn colors(&self, stops: &[CompositionColorGradientStop], to: &[Rgba]) -> Result<()> {
        for (stop, &to) in stops.iter().zip(to) {
            let animation = self.compositor.CreateColorKeyFrameAnimation()?;
            animation.InsertKeyFrameWithEasingFunction(1.0, color(to), &self.easing)?;
            self.start(&stop.cast()?, "Color", &animation.cast()?)?;
        }
        Ok(())
    }

    /// Shows a visual at once; hides it when the change is over, once it is covered.
    fn visible(&self, on: &impl windows::core::Interface, shown: bool) -> Result<()> {
        let on: Visual = on.cast()?;
        let animation = self.compositor.CreateBooleanKeyFrameAnimation()?;
        if !shown {
            animation.InsertKeyFrame(0.0, on.IsVisible()?)?;
        }
        animation.InsertKeyFrame(1.0, shown)?;
        if shown {
            animation.InsertKeyFrame(0.0, true)?;
        }
        self.start(&on.cast()?, "IsVisible", &animation.cast()?)
    }
}

fn sprite(c: &Compositor, root: &ContainerVisual) -> Result<SpriteVisual> {
    let visual = c.CreateSpriteVisual()?;
    visual.SetRelativeSizeAdjustment(v2(1.0, 1.0))?;
    root.Children()?.InsertAtTop(&visual)?;
    Ok(visual)
}

fn stops(c: &Compositor, brush: &CompositionGradientBrush, at: &[f32]) -> Result<Vec<CompositionColorGradientStop>> {
    let list = brush.ColorStops()?;
    at.iter()
        .map(|&at| {
            let stop = c.CreateColorGradientStopWithOffsetAndColor(at, color(Rgba::TRANSPARENT))?;
            list.Append(&stop)?;
            Ok(stop)
        })
        .collect()
}

fn vertical(c: &Compositor, root: &ContainerVisual) -> Result<Painted> {
    let (visual, brush) = (sprite(c, root)?, c.CreateLinearGradientBrush()?);
    brush.SetStartPoint(v2(0.0, 0.0))?;
    brush.SetEndPoint(v2(0.0, 1.0))?;
    visual.SetBrush(&brush)?;
    Ok(Painted { visual, stops: stops(c, &brush.cast()?, &[0.0, 1.0])? })
}

fn radial(c: &Compositor, root: &ContainerVisual, at: &[f32]) -> Result<(Painted, CompositionRadialGradientBrush)> {
    let (visual, brush) = (sprite(c, root)?, c.CreateRadialGradientBrush()?);
    visual.SetBrush(&brush)?;
    Ok((Painted { visual, stops: stops(c, &brush.cast()?, at)? }, brush))
}

impl Rim {
    fn new(c: &Compositor, root: &ContainerVisual) -> Result<Self> {
        let visual = c.CreateShapeVisual()?;
        root.Children()?.InsertAtTop(&visual)?;
        let geometry = c.CreateRoundedRectangleGeometry()?;
        let edge = c.CreateLinearGradientBrush()?;
        let edge_stops = stops(c, &edge.cast()?, &[0.0, 0.3, 0.7, 1.0])?;
        let glint = c.CreateRadialGradientBrush()?;
        glint.SetMappingMode(CompositionMappingMode::Absolute)?;
        let glint_stops = stops(c, &glint.cast()?, &[0.0, 1.0])?;
        let bevel_brush = c.CreateLinearGradientBrush()?;
        let bevel_stops = stops(c, &bevel_brush.cast()?, &[0.0, 0.3, 0.7, 1.0])?;
        let shape = |along: &CompositionRoundedRectangleGeometry, brush: &CompositionGradientBrush| {
            let shape = c.CreateSpriteShapeWithGeometry(along)?;
            shape.SetStrokeBrush(brush)?;
            visual.Shapes()?.Append(&shape)?;
            Ok::<_, windows::core::Error>(shape)
        };
        let bevel = (0..BEVEL)
            .map(|_| {
                let along = c.CreateRoundedRectangleGeometry()?;
                Ok((shape(&along, &bevel_brush.cast()?)?, along))
            })
            .collect::<Result<_>>()?;
        let shapes = [shape(&geometry, &edge.cast()?)?, shape(&geometry, &glint.cast()?)?];
        Ok(Self { visual, geometry, shapes, edge, edge_stops, bevel, bevel_brush, bevel_stops, glint, glint_stops })
    }
}

/// Windows materials change over this long when a window gains or loses the focus.
const ACTIVATION: Glide =
    Glide { duration: Duration::from_millis(190), easing: CubicBezier::new(0.33, 0.0, 0.67, 1.0) };

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    let result = unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if matches!(
        msg,
        WM_ACTIVATE
            | WM_WINDOWPOSCHANGED
            | WM_DPICHANGED
            | WM_MOUSEMOVE
            | WM_NCMOUSEMOVE
            | WM_MOUSELEAVE
            | WM_NCMOUSELEAVE
    ) {
        zuno_core::ffi::guard(
            "window material",
            || (),
            || {
                LAYERS.with(|layers| {
                    // Busy only while the layer itself is being changed, which sets it up to date.
                    if let Ok(mut layers) = layers.try_borrow_mut()
                        && let Some(layer) = layers.get_mut(&(hwnd.0 as isize))
                        && let Err(e) = layer.message(msg, wparam, lparam, ACTIVATION)
                    {
                        eprintln!("window material: {e}");
                    }
                })
            },
        );
    }
    if msg == WM_NCDESTROY {
        remove(hwnd);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_falls_from_the_middle_of_the_screen() {
        assert_eq!(light_from((560.0, 1360.0), 960.0), 0.5);
        assert!(light_from((0.0, 800.0), 960.0) > 0.85, "a window on the left is lit from its right");
        assert!(light_from((1120.0, 1920.0), 960.0) < 0.15);
        assert_eq!(light_from((0.0, 0.0), 960.0), 0.88);
    }
}
