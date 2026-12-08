//! Live DWM thumbnails of app windows composited into the dock window: the previews of the rich
//! hover card (v12 T5). DWM draws them, so they cost no CPU copy and exist only while the card is
//! open.

use windows::Win32::{
    Foundation::RECT,
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_SOURCECLIENTAREAONLY,
        DWM_TNP_VISIBLE, DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
        DwmUpdateThumbnailProperties,
    },
};

use crate::{geometry::Rect, window::desktop::hwnd};

/// The thumbnails currently registered on one destination window.
#[derive(Default)]
pub struct Thumbnails {
    live: Vec<isize>,
}

impl Thumbnails {
    /// Replaces the shown thumbnails: each source window fitted (aspect kept, centred) into its
    /// rectangle, in client pixels of `dest`.
    pub fn show(&mut self, dest: isize, sources: &[(isize, Rect)]) {
        self.clear();
        for &(source, slot) in sources {
            let Ok(id) = (unsafe { DwmRegisterThumbnail(hwnd(dest), hwnd(source)) }) else { continue };
            let size = unsafe { DwmQueryThumbnailSourceSize(id) }.unwrap_or_default();
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY | DWM_TNP_OPACITY,
                rcDestination: fit(slot, size.cx, size.cy),
                opacity: 255,
                fVisible: true.into(),
                fSourceClientAreaOnly: false.into(),
                ..Default::default()
            };
            unsafe {
                let _ = DwmUpdateThumbnailProperties(id, &props);
            }
            self.live.push(id);
        }
    }

    pub fn clear(&mut self) {
        for id in self.live.drain(..) {
            unsafe {
                let _ = DwmUnregisterThumbnail(id);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }
}

impl Drop for Thumbnails {
    fn drop(&mut self) {
        self.clear();
    }
}

/// `slot` shrunk to the source's aspect ratio, centred.
fn fit(slot: Rect, width: i32, height: i32) -> RECT {
    let (sw, sh) = (slot.right - slot.left, slot.bottom - slot.top);
    if width <= 0 || height <= 0 || sw <= 0 || sh <= 0 {
        return RECT { left: slot.left, top: slot.top, right: slot.right, bottom: slot.bottom };
    }
    let scale = (sw as f64 / width as f64).min(sh as f64 / height as f64);
    let (w, h) = ((width as f64 * scale).round() as i32, (height as f64 * scale).round() as i32);
    let (left, top) = (slot.left + (sw - w) / 2, slot.top + (sh - h) / 2);
    RECT { left, top, right: left + w, bottom: top + h }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_aspect_and_centres() {
        let slot = Rect { left: 10, top: 20, right: 138, bottom: 92 };
        let r = fit(slot, 1920, 1080);
        assert_eq!((r.left, r.right), (10, 138));
        assert_eq!(r.bottom - r.top, 72);
        let tall = fit(slot, 500, 1000);
        assert_eq!((tall.top, tall.bottom), (20, 92));
        assert_eq!(tall.left - slot.left, slot.right - tall.right);
    }
}
