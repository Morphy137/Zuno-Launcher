//! User-selected artwork in the hub's background layer.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use zuno_core::config::Decoration;
use zuno_shell::gpui::{
    App, Bounds, ImageSource, IntoElement, ObjectFit, Pixels, RenderImage, SharedString, Size, Styled as _,
    StyledImage as _, Window, img, point, px, size,
};

use crate::picture::{self, Fit};

/// Reserve the title bar, footer and widgets column in logical pixels.
pub(super) fn safe_area(viewport: Size<Pixels>, left: Pixels, zoom: f32) -> Bounds<Pixels> {
    let top = px(zuno_ui::components::TITLE_BAR_HEIGHT * zoom).min(viewport.height).max(px(0.0));
    let footer = px((super::home::FOOTER_INSET + super::home::ACTION_SIZE + super::home::COLUMN_GAP) * zoom + 1.0);
    Bounds::new(
        point(px(0.0), top),
        size(left.max(px(0.0)).min(viewport.width.max(px(0.0))), (viewport.height - top - footer).max(px(0.0))),
    )
}

/// Cap the column to what an expanded panel can fit within the native work area.
pub(super) fn stable_left(left: Pixels, work_width: i32, frame_width: i32, scale: f32, zoom: f32) -> Pixels {
    let max_client = (work_width - frame_width).max(0) as f32 / scale;
    left.min(px((max_client - super::PANEL_WIDTH * zoom - 1.0).max(0.0))).max(px(0.0))
}

/// A square fitting box positioned along the safe area's available travel.
pub(super) fn bounds(viewport: Size<Pixels>, safe: Bounds<Pixels>, decoration: &Decoration) -> Bounds<Pixels> {
    let side = (viewport.width.min(viewport.height).max(px(0.0)) * (f32::from(decoration.size.clamp(10, 70)) / 100.0))
        .min(safe.size.width)
        .min(safe.size.height);
    let x = safe.origin.x + (safe.size.width - side) * (f32::from(decoration.x.min(100)) / 100.0);
    let y = safe.origin.y + (safe.size.height - side) * (f32::from(decoration.y.min(100)) / 100.0);
    Bounds::new(point(x, y), size(side, side))
}

/// Quantize in device px so resizing, sliding the size control and moving between DPI scales
/// share a small set of cached pictures. Each bake remains close to the actual display size.
fn bake_size(side: Pixels, scale: f32) -> Size<Pixels> {
    let device = (f32::from(side) * scale).ceil().clamp(16.0, 2048.0) as u32;
    let bucket = px(device.next_power_of_two() as f32 / scale);
    size(bucket, bucket)
}

#[derive(Default)]
pub(super) struct Art {
    active: Option<Active>,
}

struct Active {
    path: PathBuf,
    id: SharedString,
    /// Keep the last ready size while a new size of the same picture is being baked.
    ready: Option<Arc<RenderImage>>,
}

impl Art {
    /// Evict the removed image and its pending bakes. Reselecting the same file gets a new identity.
    pub(super) fn invalidate(&mut self, cx: &mut App) {
        if let Some(active) = self.active.take() {
            picture::evict(&active.id, cx);
        }
    }

    fn select(&mut self, decoration: Option<&Decoration>, cx: &mut App) -> Option<&mut Active> {
        let path = decoration.and_then(Decoration::local_path);
        if self.active.as_ref().map(|a| a.path.as_path()) != path {
            self.invalidate(cx);
            self.active = path.map(|path| {
                static NEXT_ID: AtomicU64 = AtomicU64::new(0);
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                Active { path: path.to_path_buf(), id: format!("hub-decoration:{id}").into(), ready: None }
            });
        }
        self.active.as_mut()
    }

    /// The settings thumbnail uses the same scoped cache and the same device-size buckets.
    pub(super) fn preview(
        &mut self,
        decoration: &Decoration,
        side: Pixels,
        window: &Window,
        cx: &mut App,
    ) -> Option<ImageSource> {
        let active = self.select(Some(decoration), cx)?;
        Some(picture::scoped_file(
            active.id.clone(),
            &active.path,
            bake_size(side, window.scale_factor()),
            Fit::Contain,
        ))
    }

    pub(super) fn render(
        &mut self,
        decoration: Option<&Decoration>,
        opacity: f32,
        safe: Bounds<Pixels>,
        reference: Size<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<impl IntoElement + use<>> {
        let active = self.select(decoration, cx)?;
        let decoration = decoration?;
        let rect = bounds(reference, safe, decoration);
        if rect.size.width <= px(0.0) {
            return None;
        }
        let source = picture::scoped_file(
            active.id.clone(),
            &active.path,
            bake_size(rect.size.width, window.scale_factor()),
            Fit::Contain,
        );
        if let ImageSource::Custom(load) = source
            && let Some(Ok(image)) = load(window, cx)
        {
            active.ready = Some(image);
        }
        let image = active.ready.as_ref()?.clone();
        Some(
            img(image)
                .absolute()
                .left(rect.origin.x)
                .top(rect.origin.y)
                .w(rect.size.width)
                .h(rect.size.height)
                .object_fit(ObjectFit::Contain)
                .opacity(f32::from(decoration.opacity.clamp(5, 60)) / 100.0 * opacity),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_spans_the_available_travel() {
        let viewport = size(px(800.0), px(400.0));
        let mut decoration = Decoration { x: 0, y: 0, size: 50, ..Default::default() };
        assert_eq!(
            bounds(viewport, Bounds::new(point(px(0.0), px(0.0)), viewport), &decoration),
            Bounds::new(point(px(0.0), px(0.0)), size(px(200.0), px(200.0)))
        );
        decoration.x = 100;
        decoration.y = 100;
        assert_eq!(
            bounds(viewport, Bounds::new(point(px(0.0), px(0.0)), viewport), &decoration).origin,
            point(px(600.0), px(200.0))
        );
        decoration.x = 50;
        decoration.y = 50;
        assert_eq!(
            bounds(viewport, Bounds::new(point(px(0.0), px(0.0)), viewport), &decoration).origin,
            point(px(300.0), px(100.0))
        );
    }

    #[test]
    fn safe_bounds_keep_art_out_of_reserved_regions_at_all_positions() {
        for zoom in [1.0, 1.5, 2.0] {
            for left in [px(520.0), px(700.0), px(-5.0), px(2000.0)] {
                let viewport = size(px(800.0), px(600.0));
                let safe = safe_area(viewport, left, zoom);
                for position in [0, 50, 100] {
                    let decoration = Decoration { x: position, y: position, size: 70, ..Default::default() };
                    let rect = bounds(viewport, safe, &decoration);
                    assert!(rect.origin.x >= safe.origin.x && rect.origin.y >= safe.origin.y);
                    assert!(rect.origin.x + rect.size.width <= safe.origin.x + safe.size.width);
                    assert!(rect.origin.y + rect.size.height <= safe.origin.y + safe.size.height);
                }
            }
        }
    }

    #[test]
    fn tall_window_keeps_position_when_panel_changes_width() {
        let decoration = Decoration { x: 70, y: 80, size: 70, ..Default::default() };
        for zoom in [1.0, 1.5] {
            let left = px(600.0);
            let expanded = size(left + px(super::super::PANEL_WIDTH * zoom + 1.0), px(1200.0));
            let collapsed = size(left + px(super::super::RAIL_WIDTH * zoom + 1.0), px(1200.0));
            let expanded_safe = safe_area(expanded, left, zoom);
            let collapsed_safe = safe_area(collapsed, left, zoom);
            assert_eq!(bounds(expanded, expanded_safe, &decoration), bounds(expanded, collapsed_safe, &decoration));
        }
    }

    #[test]
    fn work_area_limit_preserves_safe_area_across_panel_changes() {
        for scale in [1.0, 1.5, 2.0] {
            let zoom = 1.25;
            let work = (1200.0 * scale) as i32;
            let frame = (16.0 * scale) as i32;
            let expanded_left = stable_left(px(1400.0), work, frame, scale, zoom);
            let collapsed_left = stable_left(px(1500.0), work, frame, scale, zoom);
            assert_eq!(expanded_left, collapsed_left);
            assert_eq!(expanded_left, px(1200.0 - 16.0 - super::super::PANEL_WIDTH * zoom - 1.0));
            assert_eq!(stable_left(px(400.0), work, frame, scale, zoom), px(400.0));
            assert_eq!(stable_left(px(400.0), 10, 20, scale, zoom), px(0.0));
        }
    }

    #[test]
    fn resizing_and_dpi_changes_reuse_device_size_buckets() {
        assert_eq!(bake_size(px(101.0), 1.0), size(px(128.0), px(128.0)));
        assert_eq!(bake_size(px(127.0), 1.0), size(px(128.0), px(128.0)));
        assert_eq!(bake_size(px(61.0), 2.0), size(px(64.0), px(64.0)));
        assert_eq!(bake_size(px(100.0), 1.5).width * 1.5, px(256.0));
        assert_eq!(bake_size(px(4000.0), 1.0).width, px(2048.0));
    }
}
