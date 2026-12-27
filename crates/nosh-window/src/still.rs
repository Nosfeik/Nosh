//! The window as a picture, without a screen: for the tests, and to look at
//! it.

use crate::{App, Frame};

/// Draws it and gives its size and its pixels, red first and with
/// transparent corners.
pub fn still(app: &mut App) -> (u32, u32, Vec<u8>) {
    let side = |logical: f32| (logical * app.scale).round() as u32;
    let (width, height) = (side(app.size.0), side(app.size.1));
    let mut pixels = vec![0; width as usize * height as usize * 4];
    app.draw(&mut pixels, width, (0, 0), Frame::Round);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        // The corners: a picture does not have the alpha in its colors.
        let alpha = u16::from(pixel[3]);
        if alpha > 0 && alpha < 255 {
            for channel in &mut pixel[..3] {
                *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }
    (width, height, pixels)
}
