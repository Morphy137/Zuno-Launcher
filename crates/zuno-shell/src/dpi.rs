//! Logical ↔ physical pixel math for the Win32 side of the shell. GPUI works in logical pixels;
//! regions, window positions and offsets passed to Win32 are physical. All pure.

/// Windows' reference DPI (100 % scale).
pub const BASE_DPI: u32 = 96;

/// Scale factor of a window or monitor DPI (`120` → `1.25`).
pub fn scale_of(dpi: u32) -> f32 {
    if dpi == 0 { 1.0 } else { dpi as f32 / BASE_DPI as f32 }
}

/// Logical px → physical px, rounded to the nearest pixel (halves away from zero, like GPUI).
pub fn to_physical(logical: f32, scale: f32) -> i32 {
    (logical * scale).round() as i32
}

/// Physical px → logical px.
pub fn to_logical(physical: i32, scale: f32) -> f32 {
    physical as f32 / scale
}

/// A logical point in physical px.
pub fn point_to_physical((x, y): (f32, f32), scale: f32) -> (i32, i32) {
    (to_physical(x, scale), to_physical(y, scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn common_scales() {
        assert_eq!(scale_of(96), 1.0);
        assert_eq!(scale_of(120), 1.25);
        assert_eq!(scale_of(144), 1.5);
        assert_eq!(scale_of(192), 2.0);
        assert_eq!(scale_of(0), 1.0);
    }

    #[test]
    fn rounds_to_nearest_pixel() {
        assert_eq!(to_physical(48.0, 1.25), 60);
        assert_eq!(to_physical(48.0, 1.5), 72);
        assert_eq!(to_physical(13.0, 1.25), 16); // 16.25
        assert_eq!(to_physical(14.0, 1.25), 18); // 17.5 rounds up
        assert_eq!(to_physical(-14.0, 1.25), -18);
        assert_eq!(point_to_physical((10.0, 3.0), 1.5), (15, 5)); // 4.5 rounds up
    }

    #[test]
    fn round_trip() {
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for px in [0, 1, 37, 1920] {
                let back = to_physical(to_logical(px, scale), scale);
                assert_eq!(back, px, "{px} at {scale}");
            }
        }
    }
}
