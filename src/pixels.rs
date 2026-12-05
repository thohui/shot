use std::error::Error;

use wayrs_client::protocol::wl_shm;

use crate::output::Screen;
use crate::selection::Rect;
use crate::shm::BufferInfo;

/// Stitches the selected part of every screen into one image.
pub fn compose(screens: &[Screen], rect: Rect) -> (Vec<u8>, BufferInfo) {
    let scale = screens
        .iter()
        .filter(|s| s.visible(rect).is_some())
        .map(Screen::scale)
        .fold(0.0, f64::max);
    let width = ((rect.width * scale).round() as u32).max(1);
    let height = ((rect.height * scale).round() as u32).max(1);
    let stride = width as usize * 4;
    let mut out = vec![0; stride * height as usize]; // transparent where there is no output

    for screen in screens {
        let s = screen.scale();
        let map = |d: u32, start: f64, origin: i32, len: i32, max: u32| {
            let l = start + (d as f64 + 0.5) / scale - origin as f64;
            (0.0..len as f64)
                .contains(&l)
                .then(|| ((l * s) as usize).min(max as usize - 1))
        };
        let o = screen.output;
        let cols: Vec<_> = (0..width)
            .map(|dx| map(dx, rect.x, o.x, o.width, screen.info.width))
            .collect();
        for dy in 0..height {
            let Some(sy) = map(dy, rect.y, o.y, o.height, screen.info.height) else {
                continue;
            };
            let src_row = &screen.pixels[sy * screen.info.stride as usize..];
            let dst_row = &mut out[dy as usize * stride..];
            for (dx, sx) in cols.iter().enumerate() {
                if let Some(sx) = sx {
                    dst_row[dx * 4..dx * 4 + 4].copy_from_slice(&src_row[sx * 4..sx * 4 + 4]);
                }
            }
        }
    }

    let info = BufferInfo {
        format: wl_shm::Format::Argb8888,
        width,
        height,
        stride: stride as u32,
    };
    (out, info)
}

/// Convert captured pixels to Xrgb8888/Argb8888 without row padding.
pub fn normalize(pixels: &[u8], info: BufferInfo) -> Result<(Vec<u8>, BufferInfo), Box<dyn Error>> {
    use wl_shm::Format;
    // bytes per pixel, offsets of B/G/R/A, output format
    let (bpp, [b, g, r], alpha, format) = match info.format {
        Format::Argb8888 => (4, [0, 1, 2], Some(3), Format::Argb8888),
        Format::Xrgb8888 => (4, [0, 1, 2], None, Format::Xrgb8888),
        Format::Abgr8888 => (4, [2, 1, 0], Some(3), Format::Argb8888),
        Format::Xbgr8888 => (4, [2, 1, 0], None, Format::Xrgb8888),
        Format::Rgb888 => (3, [0, 1, 2], None, Format::Xrgb8888),
        Format::Bgr888 => (3, [2, 1, 0], None, Format::Xrgb8888),
        other => return Err(format!("unsupported pixel format {other:?}").into()),
    };

    let row_len = info.width as usize * bpp;
    let mut out = Vec::with_capacity(info.width as usize * 4 * info.height as usize);
    for row in pixels
        .chunks(info.stride as usize)
        .take(info.height as usize)
    {
        for px in row[..row_len].chunks_exact(bpp) {
            let a = alpha.map_or(255, |i| px[i]);
            out.extend_from_slice(&[px[b], px[g], px[r], a]);
        }
    }
    let info = BufferInfo {
        format,
        stride: info.width * 4,
        ..info
    };
    Ok((out, info))
}

/// Convert raw pixels to PNG bytes.
pub fn encode_png(pixels: &[u8], info: BufferInfo) -> Result<Vec<u8>, Box<dyn Error>> {
    let rgba = to_rgba(pixels, info)?;
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, info.width, info.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    encoder.write_header()?.write_image_data(&rgba)?;
    Ok(png)
}

/// Convert raw shm pixels to tightly packed RGBA (no row padding).
pub fn to_rgba(pixels: &[u8], info: BufferInfo) -> Result<Vec<u8>, Box<dyn Error>> {
    // little endian: Argb8888/Xrgb8888 are stored as [B, G, R, A] / [B, G, R, x].
    let has_alpha = match info.format {
        wl_shm::Format::Argb8888 => true,
        wl_shm::Format::Xrgb8888 => false,
        other => return Err(format!("unsupported pixel format {other:?}").into()),
    };

    let row_len = info.width as usize * 4;
    let mut rgba = Vec::with_capacity(row_len * info.height as usize);
    for row in pixels
        .chunks_exact(info.stride as usize)
        .take(info.height as usize)
    {
        let (pixels, _) = row[..row_len].as_chunks::<4>();
        for px in pixels {
            let a = if has_alpha { px[3] } else { 255 };
            rgba.extend_from_slice(&[px[2], px[1], px[0], a]);
        }
    }
    Ok(rgba)
}
