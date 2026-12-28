//! Decodes the shared AVA app icon at runtime so the binary does not depend
//! on an external image codec or resource file for its window/tray icon.

use std::io::Cursor;
use std::sync::OnceLock;

pub const ICON_PNG: &[u8] = include_bytes!("../../Resources/AVA-Icon.png");

/// Iced image handle for the history header. Decoded RGBA pixels are passed
/// directly so the build does not need any image codec in Iced.
pub fn header_handle() -> iced::widget::image::Handle {
    static HANDLE: OnceLock<iced::widget::image::Handle> = OnceLock::new();
    HANDLE.get_or_init(|| decoded_handle(128)).clone()
}

/// Larger artwork for the empty history state.
pub fn large_handle() -> iced::widget::image::Handle {
    static HANDLE: OnceLock<iced::widget::image::Handle> = OnceLock::new();
    HANDLE.get_or_init(|| decoded_handle(256)).clone()
}

fn decoded_handle(size: u32) -> iced::widget::image::Handle {
    match rgba(size) {
        Some((pixels, width, height)) => {
            iced::widget::image::Handle::from_rgba(width, height, pixels)
        }
        None => iced::widget::image::Handle::from_rgba(1, 1, vec![0u8; 4]),
    }
}

/// Returns straight-alpha RGBA pixels of the icon scaled to `size` × `size`.
pub fn rgba(size: u32) -> Option<(Vec<u8>, u32, u32)> {
    let decoder = png::Decoder::new(Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let width = info.width;
    let height = info.height;
    let source = &buffer[..info.buffer_size()];
    if width == size && height == size {
        return Some((source.to_vec(), size, size));
    }

    // Area-average downscale in premultiplied-alpha space so the soft edge of
    // the icon stays clean on the dark tray and transparent panel.
    let mut output = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        let y0 = (y as u64 * height as u64 / size as u64) as usize;
        let y1 = (((y + 1) as u64 * height as u64 / size as u64) as usize).max(y0 + 1);
        for x in 0..size {
            let x0 = (x as u64 * width as u64 / size as u64) as usize;
            let x1 = (((x + 1) as u64 * width as u64 / size as u64) as usize).max(x0 + 1);
            let mut alpha_sum = 0u64;
            let mut red = 0u64;
            let mut green = 0u64;
            let mut blue = 0u64;
            let mut count = 0u64;
            for sy in y0..y1.min(height as usize) {
                for sx in x0..x1.min(width as usize) {
                    let index = (sy * width as usize + sx) * 4;
                    let alpha = source[index + 3] as u64;
                    alpha_sum += alpha;
                    red += source[index] as u64 * alpha;
                    green += source[index + 1] as u64 * alpha;
                    blue += source[index + 2] as u64 * alpha;
                    count += 1;
                }
            }
            let out = ((y * size + x) * 4) as usize;
            if count == 0 || alpha_sum == 0 {
                output[out..out + 4].fill(0);
            } else {
                output[out] = (red / alpha_sum) as u8;
                output[out + 1] = (green / alpha_sum) as u8;
                output[out + 2] = (blue / alpha_sum) as u8;
                output[out + 3] = (alpha_sum / count) as u8;
            }
        }
    }
    Some((output, size, size))
}
