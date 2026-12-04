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

#[cfg(test)]
mod tests {
    use super::*;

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
