//! Icon plates, as macOS draws them since Big Sur: an icon that does not
//! fill its square (most Windows icons, which are free-form shapes) sits on a
//! light rounded square, so the dock reads as one row of tiles. An icon that
//! is already a tile keeps its own shape.

/// The plate's corner radius as a share of its side, close to the macOS
/// squircle at dock sizes.
pub const RADIUS: f32 = 0.225;

/// The icon's side on its plate, as a share of the plate's side.
pub const INSET: f32 = 0.74;

/// Alpha above which a pixel counts as covered.
const OPAQUE: u8 = 128;

/// Whether the icon in `bgra` (premultiplied, `width` × `height`) needs a
/// plate: it covers too little of its square, or its painted part leaves a
/// wide margin, which tiles do not.
#[must_use]
pub fn needs_plate(width: u32, height: u32, bgra: &[u8]) -> bool {
    let (width, height) = (width as usize, height as usize);
    if width == 0 || height == 0 || bgra.len() < width * height * 4 {
        return false;
    }
    let mut covered = 0usize;
    let (mut left, mut top, mut right, mut bottom) = (width, height, 0usize, 0usize);
    for y in 0..height {
        for x in 0..width {
            if bgra[(y * width + x) * 4 + 3] > OPAQUE {
                covered += 1;
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    if covered == 0 {
        return false;
    }
    let area = (width * height) as f32;
    // A rounded tile covers about 90% of its square, a circle 78%.
    let coverage = covered as f32 / area;
    let span =
        ((right - left + 1) as f32 / width as f32).min((bottom - top + 1) as f32 / height as f32);
    coverage < 0.72 || span < 0.86
}

/// The share of the icon's square its tile or plate takes, centred: every
/// icon is drawn this size, so the grid reads as one row of equal tiles.
pub const TILE: f32 = 0.84;

/// The share of the icon's square a free-standing shape takes (a circle, a
/// sheet with a badge, as Office, Firefox and Docker draw theirs): a shape
/// reaching the edges of a tile's box looks bigger than a plate, whose
/// rounded corners and light edge read smaller, so it is drawn a little
/// smaller to match.
pub const SHAPE: f32 = 0.78;

/// The painted part of an icon: left, top, right and bottom, in pixels
/// (right and bottom exclusive). `None` for an empty icon.
#[must_use]
pub fn bounds(width: u32, height: u32, bgra: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || bgra.len() < w * h * 4 {
        return None;
    }
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0usize, 0usize);
    for y in 0..h {
        for x in 0..w {
            if bgra[(y * w + x) * 4 + 3] > OPAQUE {
                left = left.min(x);
                right = right.max(x);
                top = top.min(y);
                bottom = bottom.max(y);
            }
        }
    }
    (left <= right).then(|| (left as u32, top as u32, right as u32 + 1, bottom as u32 + 1))
}

/// Whether an icon that needs no plate is itself a full tile (a square or
/// rounded square that fills its box), which is cut to the plates' box; any
/// other shape keeps its outline and is drawn at [`SHAPE`].
#[must_use]
pub fn is_tile(width: u32, height: u32, bgra: &[u8]) -> bool {
    let area = (width as usize * height as usize).max(1) as f32;
    let covered = bgra
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > OPAQUE)
        .count() as f32;
    // A rounded square covers about 90% of its box, a circle 78%.
    covered / area >= 0.86
}

/// Whether the icon is mostly light (a white glyph, as Store apps give for
/// dark taskbars), so a light plate would hide it: the alpha-weighted mean
/// luminance of its pixels (premultiplied BGRA) is high.
#[must_use]
pub fn is_light(bgra: &[u8]) -> bool {
    let (mut weight, mut sum) = (0.0f64, 0.0f64);
    for px in bgra.as_chunks::<4>().0 {
        let alpha = f64::from(px[3]);
        if alpha < 16.0 {
            continue;
        }
        // Premultiplied: divide by alpha for the colour itself.
        let channel = |value: u8| f64::from(value) / alpha;
        let luminance = 0.0722 * channel(px[0]) + 0.7152 * channel(px[1]) + 0.2126 * channel(px[2]);
        weight += alpha;
        sum += alpha * luminance;
    }
    weight > 0.0 && sum / weight > 0.78
}

#[cfg(test)]
mod tests {
    fn disc(side: u32) -> Vec<u8> {
        let centre = side as f32 / 2.0;
        (0..side * side)
            .flat_map(|i| {
                let (x, y) = ((i % side) as f32 + 0.5, (i / side) as f32 + 0.5);
                let inside = (x - centre).powi(2) + (y - centre).powi(2) <= centre * centre;
                if inside {
                    [40, 40, 200, 255]
                } else {
                    [0, 0, 0, 0]
                }
            })
            .collect()
    }

    #[test]
    fn a_circle_is_a_shape_and_a_full_square_a_tile() {
        let circle = disc(64);
        assert!(!needs_plate(64, 64, &circle));
        assert!(!is_tile(64, 64, &circle));
        let square = vec![255u8; 64 * 64 * 4];
        assert!(is_tile(64, 64, &square));
        const { assert!(SHAPE < TILE) };
    }

    #[test]
    fn bounds_finds_the_painted_part() {
        let mut image = vec![0u8; 8 * 8 * 4];
        for (x, y) in [(2, 3), (5, 6)] {
            image[(y * 8 + x) * 4 + 3] = 255;
        }
        assert_eq!(bounds(8, 8, &image), Some((2, 3, 6, 7)));
        assert_eq!(bounds(8, 8, &[0u8; 256]), None);
    }

    use super::*;

    #[test]
    fn light_glyphs_are_told_from_dark_ones() {
        let white = [255u8, 255, 255, 255].repeat(16);
        let black = [0u8, 0, 0, 255].repeat(16);
        let clear = [0u8; 64];
        assert!(is_light(&white));
        assert!(!is_light(&black));
        assert!(!is_light(&clear));
        // Half-transparent white is still white.
        assert!(is_light(&[128u8, 128, 128, 128].repeat(16)));
    }

    /// A `side` × `side` image painted where `inside` says.
    fn image(side: u32, inside: impl Fn(f32, f32) -> bool) -> Vec<u8> {
        let mut bgra = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let (u, v) = (
                    (x as f32 + 0.5) / side as f32,
                    (y as f32 + 0.5) / side as f32,
                );
                let alpha = if inside(u, v) { 255 } else { 0 };
                bgra.extend_from_slice(&[alpha, alpha, alpha, alpha]);
            }
        }
        bgra
    }

    #[test]
    fn full_tiles_and_rounded_squares_keep_their_shape() {
        assert!(!needs_plate(48, 48, &image(48, |_, _| true)));
        let rounded = image(48, |u, v| {
            let (dx, dy) = ((u - 0.5).abs() - 0.28, (v - 0.5).abs() - 0.28);
            dx.max(0.0).hypot(dy.max(0.0)) <= 0.22
        });
        assert!(!needs_plate(48, 48, &rounded));
        let circle = image(48, |u, v| (u - 0.5).hypot(v - 0.5) <= 0.5);
        assert!(!needs_plate(48, 48, &circle));
    }

    #[test]
    fn free_form_and_padded_icons_get_a_plate() {
        // A folder-like shape: wide, but short.
        let folder = image(48, |_, v| (0.2..0.8).contains(&v));
        assert!(needs_plate(48, 48, &folder));
        // A tile with the usual Windows padding around it.
        let padded = image(48, |u, v| {
            (0.12..0.88).contains(&u) && (0.12..0.88).contains(&v)
        });
        assert!(needs_plate(48, 48, &padded));
        // A diagonal shape: spans the square, covers half of it.
        let triangle = image(48, |u, v| u > v);
        assert!(needs_plate(48, 48, &triangle));
    }

    #[test]
    fn empty_or_short_images_are_left_alone() {
        assert!(!needs_plate(0, 0, &[]));
        assert!(!needs_plate(4, 4, &[0; 8]));
        assert!(!needs_plate(4, 4, &[0; 64]));
    }
}
