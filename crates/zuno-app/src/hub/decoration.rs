//! User-selected artwork in the hub's background layer.

use std::{path::PathBuf, sync::Arc};

use zuno_core::config::Decoration;
use zuno_shell::gpui::{
    App, Bounds, ImageSource, IntoElement, ObjectFit, Pixels, RenderImage, Size, Styled as _, StyledImage as _, Window,
    img, point, px, size,
};

use crate::picture::{self, Fit};

/// A square fitting box, positioned in the available travel along either axis. The image itself
/// is contained in the box, so its aspect ratio is preserved even as the hub changes size.
pub(super) fn bounds(viewport: Size<Pixels>, decoration: &Decoration) -> Bounds<Pixels> {
    let side = viewport.width.min(viewport.height).max(px(0.0)) * (f32::from(decoration.size.clamp(10, 70)) / 100.0);
    let x = (viewport.width - side) * (f32::from(decoration.x.min(100)) / 100.0);
    let y = (viewport.height - side) * (f32::from(decoration.y.min(100)) / 100.0);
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
    /// Keep the last ready size while a new size of the same picture is being baked.
    ready: Option<(PathBuf, Arc<RenderImage>)>,
}

impl Art {
    pub(super) fn render(
        &mut self,
        decoration: Option<&Decoration>,
        opacity: f32,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<impl IntoElement + use<>> {
        let Some((decoration, path)) = decoration.and_then(|d| d.local_path().map(|path| (d, path))) else {
            self.ready = None;
            return None;
        };
        let rect = bounds(window.viewport_size(), decoration);
        if rect.size.width <= px(0.0) {
            return None;
        }
        if self.ready.as_ref().is_some_and(|(previous, _)| previous != path) {
            self.ready = None;
        }
        let source = picture::file(path, bake_size(rect.size.width, window.scale_factor()), Fit::Contain);
        if let ImageSource::Custom(load) = source
            && let Some(Ok(image)) = load(window, cx)
        {
            self.ready = Some((path.to_path_buf(), image));
        }
        let image = self.ready.as_ref()?.1.clone();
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
        assert_eq!(bounds(viewport, &decoration), Bounds::new(point(px(0.0), px(0.0)), size(px(200.0), px(200.0))));
        decoration.x = 100;
        decoration.y = 100;
        assert_eq!(bounds(viewport, &decoration).origin, point(px(600.0), px(200.0)));
        decoration.x = 50;
        decoration.y = 50;
        assert_eq!(bounds(viewport, &decoration).origin, point(px(300.0), px(100.0)));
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
