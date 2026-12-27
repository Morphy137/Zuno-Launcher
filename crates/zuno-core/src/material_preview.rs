//! A small picture of a window material, painted from the same [`Recipe`] the real window is
//! composed with: a pane of it over a colourful desktop with other windows. Settings shows one
//! per option, so the difference is seen before choosing.

use crate::{
    material::{Recipe, Source},
    tokens::Rgba,
};

type Pixel = [f32; 3];

/// Where the pane sits in the picture, as shares of its size: left, top, right, bottom.
pub const PANE: [f32; 4] = [0.12, 0.14, 0.88, 0.90];
/// Corner radius of the pane, logical px.
pub const PANE_RADIUS: f32 = 7.0;
/// The picture is a scale model: a blur sized for a real window would leave nothing to see.
const MODEL: f32 = 0.30;

/// The scene and the pane over it, as RGBA bytes. `size` is in px, `scale` px per logical px.
pub fn paint(recipe: Option<&Recipe>, solid: [Rgba; 2], size: (usize, usize), scale: f32) -> Vec<u8> {
    let (width, height) = (size.0.max(1), size.1.max(1));
    let mut picture = Picture::scene(width, height, true);
    let pane = [PANE[0] * width as f32, PANE[1] * height as f32, PANE[2] * width as f32, PANE[3] * height as f32];
    let inside = recipe.map(|recipe| match recipe.source {
        Source::Wallpaper => Picture::scene(width, height, false).blurred(height as f32 * 0.16),
        Source::Behind => picture.blurred(recipe.blur * MODEL * scale),
        Source::Nothing => Picture { px: picture.px.clone(), ..picture },
    });
    for y in 0..height {
        for x in 0..width {
            let at = (x as f32 + 0.5, y as f32 + 0.5);
            let distance = outside(at, pane, PANE_RADIUS * scale);
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            let i = y * width + x;
            // A soft shadow lifts the pane off the scene.
            let shadow = 0.28 * (1.0 - (distance / (6.0 * scale)).clamp(0.0, 1.0)).powi(2);
            let scene = picture.px[i].map(|c| c * (1.0 - shadow));
            let place = ((at.0 - pane[0]) / (pane[2] - pane[0]), (at.1 - pane[1]) / (pane[3] - pane[1]));
            let color = match (recipe, &inside) {
                (Some(recipe), Some(inside)) => {
                    let seen = if -distance < recipe.lens * 0.5 * scale { picture.px[i] } else { inside.px[i] };
                    let edge = (1.0 - (distance + 0.5 * scale).abs() / scale.max(1.0)).clamp(0.0, 1.0);
                    through(recipe, seen, place, edge, grain(x, y))
                }
                _ => mix(rgb(solid[0]), rgb(solid[1]), place.1),
            };
            picture.px[i] = mix(scene, color, cover);
        }
    }
    let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
    picture.px.iter().flat_map(|&[r, g, b]| [byte(r), byte(g), byte(b), 255]).collect()
}

/// What a pane of `recipe` shows at `place` (shares of the pane) over `seen`.
fn through(recipe: &Recipe, seen: Pixel, (u, v): (f32, f32), edge: f32, grain: f32) -> Pixel {
    let grey = seen[0] * 0.213 + seen[1] * 0.715 + seen[2] * 0.072;
    let mut color = seen.map(|c| (grey + (c - grey) * recipe.saturation).clamp(0.0, 1.0));
    let over = |under: Pixel, light: Rgba, share: f32| mix(under, rgb(light), f32::from(light.a) / 255.0 * share);
    color = over(color, recipe.tint[1].mix(v, recipe.tint[0]), 1.0);
    for (cloud, (x, y, reach)) in
        recipe.wash.into_iter().zip([(0.16, 0.10, 0.62), (0.98, 0.34, 0.60), (0.42, 1.06, 0.58)])
    {
        let far = ((u - x).powi(2) + (v - y).powi(2)).sqrt() / reach;
        color = over(color, cloud, (1.0 - far).clamp(0.0, 1.0).powf(0.8));
    }
    let sheen = (((u - 0.5) / 0.75).powi(2) + ((v + 0.08) / 0.42).powi(2)).sqrt();
    color = over(color, recipe.sheen, (1.0 - sheen).max(0.0));
    color = over(color, recipe.rim, edge * (0.35 + 0.6 * (1.0 - (u + v) / 2.0)));
    color.map(|c| c + (grain - 0.5) * recipe.grain * 0.8)
}

struct Picture {
    width: usize,
    height: usize,
    px: Vec<Pixel>,
}

impl Picture {
    /// A colourful wallpaper, with two windows over it when `windows`.
    fn scene(width: usize, height: usize, windows: bool) -> Self {
        let mut px = Vec::with_capacity(width * height);
        let ratio = width as f32 / height as f32;
        for y in 0..height {
            for x in 0..width {
                let (u, v) = ((x as f32 + 0.5) / width as f32, (y as f32 + 0.5) / height as f32);
                px.push(windows.then(|| window(u, v)).flatten().unwrap_or_else(|| wallpaper(u, v, ratio)));
            }
        }
        Self { width, height, px }
    }

    /// Three box blurs, close to a gaussian of deviation `sigma` px.
    fn blurred(&self, sigma: f32) -> Self {
        let radius = sigma.round() as usize;
        let mut px = self.px.clone();
        if radius > 0 {
            for _ in 0..3 {
                px = box_blur(&px, self.width, radius);
                px = box_blur(&px, self.height, radius);
            }
        }
        Self { px, ..*self }
    }
}

/// Blurs along rows of `row` pixels and returns the picture turned on its side, so that the next
/// pass blurs the other direction.
fn box_blur(px: &[Pixel], row: usize, radius: usize) -> Vec<Pixel> {
    let rows = px.len() / row;
    let mut out = vec![[0.0; 3]; px.len()];
    let share = 1.0 / (2 * radius + 1) as f32;
    for y in 0..rows {
        let at = |x: isize| px[y * row + x.clamp(0, row as isize - 1) as usize];
        let mut sum = [0.0; 3];
        for x in -(radius as isize)..=radius as isize {
            sum = std::array::from_fn(|c| sum[c] + at(x)[c]);
        }
        for x in 0..row {
            out[x * rows + y] = sum.map(|c| c * share);
            let (add, drop) = (at(x as isize + radius as isize + 1), at(x as isize - radius as isize));
            sum = std::array::from_fn(|c| sum[c] + add[c] - drop[c]);
        }
    }
    out
}

fn wallpaper(u: f32, v: f32, ratio: f32) -> Pixel {
    let mut color = mix(mix([0.16, 0.36, 0.93], [0.98, 0.55, 0.42], u), [0.45, 0.16, 0.62], v * 0.7);
    for (x, y, radius, spot) in [
        (0.14, 0.20, 0.34, [1.00, 0.80, 0.20]),
        (0.88, 0.16, 0.30, [0.10, 0.80, 0.62]),
        (0.66, 0.96, 0.42, [0.96, 0.22, 0.42]),
    ] {
        let far = (((u - x) * ratio).powi(2) + (v - y).powi(2)).sqrt();
        color = mix(color, spot, ((radius - far) * 40.0).clamp(0.0, 1.0));
    }
    color
}

/// Two windows of other apps with lines of text.
fn window(u: f32, v: f32) -> Option<Pixel> {
    let line = |v: f32, from: f32| ((v - from) / 0.09).fract() < 0.42;
    if (0.02..0.50).contains(&u) && (0.34..0.98).contains(&v) {
        Some(match () {
            () if v < 0.44 => [0.15, 0.42, 0.95],
            () if (0.06..0.44).contains(&u) && v > 0.50 && line(v, 0.50) => [0.18, 0.20, 0.26],
            () => [0.98, 0.98, 0.99],
        })
    } else if (0.60..0.98).contains(&u) && (0.30..0.80).contains(&v) {
        let text = (0.64..0.90).contains(&u) && v > 0.38 && line(v, 0.38);
        Some(if text { [0.45, 0.95, 0.60] } else { [0.07, 0.09, 0.13] })
    } else {
        None
    }
}

/// Distance from a rounded rectangle's edge in px, negative inside.
fn outside((x, y): (f32, f32), [left, top, right, bottom]: [f32; 4], radius: f32) -> f32 {
    let dx = (x - (left + right) / 2.0).abs() - (right - left) / 2.0 + radius;
    let dy = (y - (top + bottom) / 2.0).abs() - (bottom - top) / 2.0 + radius;
    (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - radius
}

fn mix(from: Pixel, to: Pixel, t: f32) -> Pixel {
    std::array::from_fn(|c| from[c] + (to[c] - from[c]) * t)
}

fn rgb(color: Rgba) -> Pixel {
    let [r, g, b, _] = color.to_f32();
    [r, g, b]
}

/// Repeatable noise, 0..1.
fn grain(x: usize, y: usize) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2C1B_3C6D);
    ((n ^ (n >> 13)) & 0xFF) as f32 / 255.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::{Appearance, MaterialPref},
        theme::Theme,
        tokens::ResolvedTheme,
    };

    const SIZE: (usize, usize) = (180, 100);

    fn picture(theme: &str, material: MaterialPref) -> Vec<u8> {
        let prefs = Appearance { material, ..Appearance::default() };
        let look = ResolvedTheme::resolve(&Theme::resolve(theme), &prefs, true);
        paint(look.recipe.as_ref(), [look.colors.surface_top, look.colors.surface_solid], SIZE, 1.0)
    }

    /// Mean difference per channel inside the pane.
    fn difference(a: &[u8], b: &[u8]) -> f32 {
        let (mut sum, mut count) = (0u32, 0u32);
        for y in 20..85 {
            for x in 30..150 {
                for c in 0..3 {
                    let i = (y * SIZE.0 + x) * 4 + c;
                    sum += u32::from(a[i].abs_diff(b[i]));
                    count += 1;
                }
            }
        }
        sum as f32 / count as f32
    }

    #[test]
    fn every_option_looks_different_in_light_and_dark_themes() {
        use MaterialPref::*;
        for theme in ["frost", "graphite", "forest", "sand"] {
            let options = [Mica, MicaAlt, Acrylic, LiquidGlass, Aurora, Solid];
            let pictures = options.map(|m| (m, picture(theme, m)));
            for (i, (a, first)) in pictures.iter().enumerate() {
                assert_eq!(first.len(), SIZE.0 * SIZE.1 * 4);
                for (b, second) in &pictures[i + 1..] {
                    let apart = difference(first, second);
                    assert!(apart > 5.0, "{theme} {a:?} and {b:?} are {apart:.1} apart");
                }
            }
        }
    }

    #[test]
    fn the_scene_is_untouched_away_from_the_pane_and_covered_by_a_solid_one() {
        let solid = picture("frost", MaterialPref::Solid);
        let glass = picture("frost", MaterialPref::LiquidGlass);
        assert_eq!(solid[..40], glass[..40]);
        // The solid pane is one smooth gradient: neighbours along a row are equal.
        let at = |x: usize| (50 * SIZE.0 + x) * 4;
        assert!((40..140).all(|x| solid[at(x)..at(x) + 3] == solid[at(40)..at(40) + 3]));
    }
}
