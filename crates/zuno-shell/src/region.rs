//! Hit-test regions (`SetWindowRgn`) described in logical client pixels and converted to the
//! physical window coordinates Win32 expects. Outside the region clicks reach the window below.
//! Pure, except [`apply`].

use zuno_core::geometry::{NotchSpec, Rect};

use crate::dpi;

/// One part of a region, in logical px relative to the window's client origin.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Closed polygon (winding fill), e.g. an outline flattened from paths.
    Polygon(Vec<(f32, f32)>),
    /// Axis-aligned rectangle.
    Rect { x: f32, y: f32, width: f32, height: f32 },
    /// The dock notch shape of `zuno-core` (shared with the Tauri dock), its left end at `x`,
    /// dilated by `margin` so anti-aliased edges are never clipped.
    Notch { spec: NotchSpec, x: f32, margin: f32 },
}

/// Union of shapes. An empty region clips the whole window: it stays shown but takes no input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Region {
    pub shapes: Vec<Shape>,
}

/// A shape in physical window coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhysicalShape {
    Polygon(Vec<(i32, i32)>),
    Rect(Rect),
}

impl Region {
    pub fn new(shapes: impl IntoIterator<Item = Shape>) -> Self {
        Self { shapes: shapes.into_iter().collect() }
    }

    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty()
    }

    /// Physical shapes for a window at `scale` whose client area starts `client_offset` physical
    /// px inside its window rectangle (regions use window coordinates, and GPUI windows keep an
    /// invisible resize border even without a frame).
    pub fn to_physical(&self, scale: f32, client_offset: (i32, i32)) -> Vec<PhysicalShape> {
        let (dx, dy) = client_offset;
        let mut out = Vec::new();
        for shape in &self.shapes {
            match shape {
                Shape::Polygon(points) => out.push(PhysicalShape::Polygon(
                    points
                        .iter()
                        .map(|&p| {
                            let (x, y) = dpi::point_to_physical(p, scale);
                            (x + dx, y + dy)
                        })
                        .collect(),
                )),
                Shape::Rect { x, y, width, height } => {
                    let (left, top) = dpi::point_to_physical((*x, *y), scale);
                    let (right, bottom) = dpi::point_to_physical((x + width, y + height), scale);
                    out.push(PhysicalShape::Rect(Rect {
                        left: left + dx,
                        top: top + dy,
                        right: right + dx,
                        bottom: bottom + dy,
                    }));
                }
                Shape::Notch { spec, x, margin } => {
                    let origin_x = dpi::to_physical(*x, scale) + dx;
                    out.extend(spec.region_spans(f64::from(scale), f64::from(*margin)).into_iter().map(
                        |(row, x0, x1)| {
                            PhysicalShape::Rect(Rect {
                                left: origin_x + x0,
                                top: row + dy,
                                right: origin_x + x1,
                                bottom: row + 1 + dy,
                            })
                        },
                    ));
                }
            }
        }
        out
    }
}

/// Sets `hwnd`'s window region to `shapes` (physical window coordinates).
#[cfg(windows)]
pub(crate) fn apply(hwnd: windows::Win32::Foundation::HWND, shapes: &[PhysicalShape]) {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{CombineRgn, CreatePolygonRgn, CreateRectRgn, DeleteObject, RGN_OR, SetWindowRgn, WINDING},
    };
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        for shape in shapes {
            let part = match shape {
                PhysicalShape::Polygon(points) => {
                    let points: Vec<POINT> = points.iter().map(|&(x, y)| POINT { x, y }).collect();
                    CreatePolygonRgn(&points, WINDING)
                }
                PhysicalShape::Rect(r) => CreateRectRgn(r.left, r.top, r.right, r.bottom),
            };
            CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        // The system owns the region after a successful call. No synchronous redraw: GPUI
        // presents through DirectComposition and repaints on its own.
        if SetWindowRgn(hwnd, Some(region), false) == 0 {
            let _ = DeleteObject(region.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygon_scales_and_offsets() {
        let region = Region::new([Shape::Polygon(vec![(0.0, 0.0), (10.0, 0.0), (10.0, 5.0)])]);
        assert_eq!(region.to_physical(1.5, (7, 0)), vec![PhysicalShape::Polygon(vec![(7, 0), (22, 0), (22, 8)])]);
    }

    #[test]
    fn rect_edges_round_independently() {
        let region = Region::new([Shape::Rect { x: 10.0, y: 2.0, width: 13.0, height: 4.0 }]);
        assert_eq!(
            region.to_physical(1.25, (0, 0)),
            vec![PhysicalShape::Rect(Rect { left: 13, top: 3, right: 29, bottom: 8 })]
        );
    }

    #[test]
    fn notch_becomes_one_rect_per_row() {
        let spec = NotchSpec::dock(200.0);
        for scale in [1.0_f32, 1.25, 1.5] {
            let region = Region::new([Shape::Notch { spec, x: 100.0, margin: 0.0 }]);
            let shapes = region.to_physical(scale, (8, 0));
            let rows = (spec.height * f64::from(scale)).ceil() as usize;
            assert_eq!(shapes.len(), rows, "scale {scale}");
            let origin = dpi::to_physical(100.0, scale) + 8;
            // The bottom row is the narrowest point of the body: inside the outer corners.
            let PhysicalShape::Rect(last) = shapes.last().unwrap() else { panic!() };
            assert!(last.left > origin && last.right < origin + dpi::to_physical(200.0, scale));
            // The top row spans the shoulders: from the origin to the full width.
            let PhysicalShape::Rect(first) = &shapes[0] else { panic!() };
            assert_eq!(first.top, 0);
            assert!(first.left <= origin + 1);
        }
    }

    #[test]
    fn floating_island_region_offsets_by_top_gap_and_stays_non_negative() {
        let spec =
            NotchSpec { width: 200.0, height: 48.0, shoulder: 0.0, corner: 16.0, top_gap: 6.0, top_corner: 16.0 };
        for scale in [1.0_f32, 1.25, 1.5] {
            let unpadded = Region::new([Shape::Notch { spec, x: 100.0, margin: 0.0 }]).to_physical(scale, (0, 0));
            let PhysicalShape::Rect(first) = unpadded.first().unwrap() else { panic!() };
            let PhysicalShape::Rect(last) = unpadded.last().unwrap() else { panic!() };
            assert_eq!(first.top, dpi::to_physical(6.0, scale));
            assert_eq!(last.bottom, dpi::to_physical(6.0, scale) + (48.0 * f64::from(scale)).ceil() as i32);

            let dilated = Region::new([Shape::Notch { spec, x: 100.0, margin: 2.0 }]).to_physical(scale, (0, 0));
            let PhysicalShape::Rect(d_first) = dilated.first().unwrap() else { panic!() };
            assert!(d_first.top >= 0);
            assert!(d_first.top < first.top);
        }
    }

    #[test]
    fn empty_region_clips_everything() {
        assert!(Region::default().to_physical(1.0, (0, 0)).is_empty());
    }
}
