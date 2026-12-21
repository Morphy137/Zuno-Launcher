//! `box-shadow` values as typed layers.

use super::color::Rgba;

/// One shadow layer (`[inset] x y blur [spread] color`), logical px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Rgba,
    pub inset: bool,
}

impl Shadow {
    pub const fn new(x: f32, y: f32, blur: f32, color: Rgba) -> Self {
        Self { x, y, blur, spread: 0.0, color, inset: false }
    }

    pub const fn inset(x: f32, y: f32, blur: f32, color: Rgba) -> Self {
        Self { x, y, blur, spread: 0.0, color, inset: true }
    }

    #[cfg(test)]
    fn css(&self) -> String {
        let length = |v: f32| if v == 0.0 { "0".to_string() } else { format!("{v}px") };
        let mut out = String::new();
        if self.inset {
            out.push_str("inset ");
        }
        out.push_str(&format!("{} {} {}", length(self.x), length(self.y), length(self.blur)));
        if self.spread != 0.0 {
            out.push(' ');
            out.push_str(&length(self.spread));
        }
        out.push(' ');
        out.push_str(&self.color.css());
        out
    }

    fn parse(layer: &str) -> Option<Self> {
        let mut shadow = Self::new(0.0, 0.0, 0.0, Rgba::TRANSPARENT);
        let (mut lengths, mut color) = ([0.0f32; 4], None);
        let mut count = 0;
        for token in split_outside_parens(layer, char::is_whitespace) {
            if token.eq_ignore_ascii_case("inset") {
                shadow.inset = true;
            } else if let Some(c) = Rgba::parse(token) {
                color = Some(c);
            } else {
                let number = token.strip_suffix("px").unwrap_or(token);
                *lengths.get_mut(count)? = number.parse().ok()?;
                count += 1;
            }
        }
        if !(2..=4).contains(&count) {
            return None;
        }
        shadow.x = lengths[0];
        shadow.y = lengths[1];
        shadow.blur = lengths[2];
        shadow.spread = lengths[3];
        shadow.color = color?;
        Some(shadow)
    }
}

/// Layers of one `box-shadow`, painted first-on-top; empty is `none`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shadows(pub Vec<Shadow>);

impl Shadows {
    pub const NONE: Self = Self(Vec::new());

    /// A comma-separated list of layers, or `none`. `None` when anything in it is not understood
    /// (the theme reader then takes the default theme's shadow instead of guessing).
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        if value.eq_ignore_ascii_case("none") {
            return Some(Self::NONE);
        }
        split_outside_parens(value, |c| c == ',')
            .into_iter()
            .map(Shadow::parse)
            .collect::<Option<Vec<_>>>()
            .filter(|l| !l.is_empty())
            .map(Self)
    }

    #[cfg(test)]
    pub fn css(&self) -> String {
        if self.0.is_empty() { "none".into() } else { self.0.iter().map(Shadow::css).collect::<Vec<_>>().join(", ") }
    }

    pub fn layers(&self) -> &[Shadow] {
        &self.0
    }
}

/// Splits on `sep` where it is not inside parentheses, dropping empty pieces.
fn split_outside_parens(value: &str, sep: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut parts, mut depth, mut start) = (Vec::new(), 0usize, 0usize);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 && sep(c) => {
                parts.push(&value[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts.into_iter().map(str::trim).filter(|p| !p.is_empty()).collect()
}
