use std::error::Error;

use wayrs_client::protocol::wl_shm;

use crate::selection::Region;
use crate::shm::BufferInfo;

pub fn crop(pixels: &[u8], info: BufferInfo, region: Region) -> (Vec<u8>, BufferInfo) {
    let row_len = region.width as usize * 4;
    let mut out = Vec::with_capacity(row_len * region.height as usize);
    for y in region.y..region.y + region.height {
        let start = y as usize * info.stride as usize + region.x as usize * 4;
        out.extend_from_slice(&pixels[start..start + row_len]);
    }
    let info = BufferInfo {
        width: region.width,
        height: region.height,
        stride: region.width * 4,
        ..info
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
