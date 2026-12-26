//! Colour maths shared by the accent and material rules: hex, HSL, WCAG contrast and blending.

/// `#RRGGBB` (case-insensitive); anything else is not a usable accent.
pub fn parse_rgb(value: &str) -> Option<[u8; 3]> {
    let hex = value.strip_prefix('#').filter(|h| h.len() == 6)?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

/// Any `#RRGGBB` or `#RRGGBBAA` token as RGB plus alpha (0..=1).
pub(crate) fn parse_rgba(value: &str) -> Option<([u8; 3], f64)> {
    let [r, g, b, a] = crate::geometry::parse_hex_color(value)?;
    Some(([r, g, b], f64::from(a) / 255.0))
}

pub(crate) fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(crate) fn hex_alpha(rgb: [u8; 3], alpha: f64) -> String {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 255 { hex(rgb) } else { format!("{}{a:02X}", hex(rgb)) }
}

/// WCAG relative luminance.
pub(crate) fn luminance(rgb: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2])
}

/// WCAG contrast ratio (1..=21).
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub(crate) fn to_hsl([r, g, b]: [u8; 3]) -> (f64, f64, f64) {
    let (r, g, b) = (f64::from(r) / 255.0, f64::from(g) / 255.0, f64::from(b) / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

pub(crate) fn from_hsl(h: f64, s: f64, l: f64) -> [u8; 3] {
    let channel = |t: f64| {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let t = t.rem_euclid(1.0);
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    [channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0)]
}

/// `rgb` with its HSL lightness moved by `delta` (−1..=1).
pub(crate) fn shift(rgb: [u8; 3], delta: f64) -> [u8; 3] {
    let (h, s, l) = to_hsl(rgb);
    from_hsl(h, s, (l + delta).clamp(0.0, 1.0))
}

/// Darkens (on a light surface) or lightens (on a dark one) `rgb` until it reaches `min`
/// contrast against `background`.
pub(crate) fn readable(rgb: [u8; 3], background: [u8; 3], min: f64, dark: bool) -> [u8; 3] {
    let mut out = rgb;
    for _ in 0..40 {
        if contrast(out, background) >= min {
            break;
        }
        out = shift(out, if dark { 0.02 } else { -0.02 });
    }
    out
}

/// `rgb` at `alpha` over an opaque `under`.
pub(crate) fn blend(rgb: [u8; 3], alpha: f64, under: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|i| (f64::from(rgb[i]) * alpha + f64::from(under[i]) * (1.0 - alpha)).round() as u8)
}
