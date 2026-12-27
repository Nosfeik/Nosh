//! The shadow of a floating window: worked out at each point, so that no
//! picture of it has to be kept.

/// The room it takes around the window, more or less, in logical pixels.
const ROOM: f32 = 40.0;
const DOWN: f32 = 6.0;
const DARK: f32 = 0.42;

/// As many logical pixels as give a whole number of real ones: the window
/// has to start on one.
pub fn margin(scale: f32) -> i32 {
    let off = |m: i32| {
        let real = m as f32 * scale;
        (real - real.round()).abs()
    };
    let around = (ROOM as i32)..(ROOM as i32 + 20);
    around
        .min_by(|a, b| off(*a).total_cmp(&off(*b)).then(a.cmp(b)))
        .unwrap_or(ROOM as i32)
}

/// How dark it is at a point, 0 to 1. The point and the size of the window
/// in real pixels, from the corner of the window.
pub fn at(x: f32, y: f32, (w, h): (f32, f32), radius: f32, scale: f32) -> f32 {
    // From the middle, and only one of the four corners.
    let dx = ((x - w / 2.0).abs() - (w / 2.0 - radius)).max(0.0);
    let dy = ((y - DOWN * scale - h / 2.0).abs() - (h / 2.0 - radius)).max(0.0);
    let out = (dx.hypot(dy) - radius).max(0.0) / ((ROOM - DOWN) * scale);
    let left = (1.0 - out).max(0.0);
    DARK * left * left * left
}

/// Draws it around a window of `w` by `h` that starts at `origin`. Only what
/// is out of the window.
pub fn draw(
    pixels: &mut [u8],
    wide: usize,
    origin: (i32, i32),
    (w, h): (i32, i32),
    radius: f32,
    scale: f32,
) {
    let size = (w as f32, h as f32);
    for (n, row) in pixels.chunks_exact_mut(wide * 4).enumerate() {
        let y = n as i32 - origin.1;
        let inside = (0..h).contains(&y);
        for (m, pixel) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = m as i32 - origin.0;
            if inside && (0..w).contains(&x) {
                continue;
            }
            let dark = at(x as f32 + 0.5, y as f32 + 0.5, size, radius, scale);
            *pixel = [0, 0, 0, (dark * 255.0).round() as u8];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_starts_on_a_whole_pixel() {
        for scale in [
            1.0f32,
            1.25,
            160.0 / 120.0,
            1.5,
            1.6,
            1.75,
            200.0 / 120.0,
            2.0,
        ] {
            let real = margin(scale) as f32 * scale;
            assert!((real - real.round()).abs() < 0.01, "{scale}: {real}");
        }
    }

    #[test]
    fn it_ends_before_its_room_does() {
        let size = (1000.0, 700.0);
        assert!(at(500.0, 699.0, size, 24.0, 1.0) > 0.4);
        for (x, y) in [(-ROOM, 300.0), (500.0, -ROOM), (500.0, 700.0 + ROOM)] {
            assert!(at(x, y, size, 24.0, 1.0) < 0.004, "{x},{y}");
        }
    }
}
