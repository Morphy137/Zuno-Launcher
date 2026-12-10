//! RGBA colors and the vertical gradients built from them.

/// A non-premultiplied sRGB color with 8-bit channels, the same precision as the `#RRGGBBAA`
/// tokens in the theme files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Self = Self { r: 0, g: 0, b: 0, a: 0 };

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// `#RRGGBB`, `#RRGGBBAA`, `rgb(r, g, b)` or `rgba(r, g, b, a)` (comma form, `a` in 0..=1).
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if let Some([r, g, b, a]) = crate::geometry::parse_hex_color(value) {
            return Some(Self { r, g, b, a });
        }
        let args = value
            .strip_prefix("rgba(")
            .or_else(|| value.strip_prefix("rgb("))?
            .strip_suffix(')')?
            .split(',')
            .map(|part| part.trim().parse::<f64>().ok())
            .collect::<Option<Vec<_>>>()?;
        let channel = |v: f64| v.round().clamp(0.0, 255.0) as u8;
        match args[..] {
            [r, g, b] => Some(Self::new(channel(r), channel(g), channel(b), 255)),
            [r, g, b, a] => Some(Self::new(channel(r), channel(g), channel(b), channel(a * 255.0))),
            _ => None,
        }
    }

    /// The `#RRGGBB` or (when translucent) `#RRGGBBAA` form the theme files use.
    #[cfg(test)]
    pub fn css(self) -> String {
        let Self { r, g, b, a } = self;
        if a == 255 { format!("#{r:02X}{g:02X}{b:02X}") } else { format!("#{r:02X}{g:02X}{b:02X}{a:02X}") }
    }

    pub fn rgb(self) -> [u8; 3] {
        [self.r, self.g, self.b]
    }

    /// Channels as 0..=1 floats, straight (non-premultiplied) alpha.
    pub fn to_f32(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a].map(|c| f32::from(c) / 255.0)
    }

    /// The color with its alpha scaled by `opacity` (0..=1).
    pub fn with_opacity(self, opacity: f32) -> Self {
        Self { a: (f32::from(self.a) * opacity.clamp(0.0, 1.0)).round() as u8, ..self }
    }

    /// CSS `color-mix(in srgb, self weight%, other)`: premultiplied interpolation.
    pub fn mix(self, weight: f32, other: Self) -> Self {
        let (p, q) = (weight.clamp(0.0, 1.0), 1.0 - weight.clamp(0.0, 1.0));
        let (a1, a2) = (f32::from(self.a) / 255.0, f32::from(other.a) / 255.0);
        let alpha = a1 * p + a2 * q;
        if alpha <= 0.0 {
            return Self::TRANSPARENT;
        }
        let channel = |c1: u8, c2: u8| ((f32::from(c1) * a1 * p + f32::from(c2) * a2 * q) / alpha).round() as u8;
        Self::new(
            channel(self.r, other.r),
            channel(self.g, other.g),
            channel(self.b, other.b),
            (alpha * 255.0).round() as u8,
        )
    }
}

/// One color stop of a vertical gradient; `at` runs from 0 (top) to 1 (bottom).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub at: f32,
    pub color: Rgba,
}

/// A top-to-bottom linear gradient, the only direction the UI paints (except the accent swatch
/// of the theme cards, which is a preview).
#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub stops: Vec<Stop>,
}

impl Gradient {
    /// Two stops: `top` at 0 and `bottom` at 1.
    pub fn vertical(top: Rgba, bottom: Rgba) -> Self {
        Self { stops: vec![Stop { at: 0.0, color: top }, Stop { at: 1.0, color: bottom }] }
    }

    pub fn top(&self) -> Rgba {
        self.stops.first().map_or(Rgba::TRANSPARENT, |s| s.color)
    }

    pub fn bottom(&self) -> Rgba {
        self.stops.last().map_or(Rgba::TRANSPARENT, |s| s.color)
    }
}
