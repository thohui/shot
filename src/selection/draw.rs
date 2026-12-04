use super::Region;
use crate::shm::BufferInfo;

const BORDER: u32 = 2;
const WHITE: [u8; 4] = [255; 4];

pub fn dim(pixels: &[u8]) -> Vec<u8> {
    pixels.iter().map(|&c| c / 2).collect()
}

pub fn draw(
    buf: &mut [u8],
    pixels: &[u8],
    dimmed: &[u8],
    info: BufferInfo,
    region: Option<Region>,
) {
    buf.copy_from_slice(dimmed);
    let Some(r) = region else { return };
    let stride = info.stride as usize;

    for y in r.y..r.y + r.height {
        let start = y as usize * stride + r.x as usize * 4;
        let end = start + r.width as usize * 4;
        buf[start..end].copy_from_slice(&pixels[start..end]);
    }

    let b = BORDER.min(r.width).min(r.height);
    fill(buf, stride, r.x, r.y, r.width, b);
    fill(buf, stride, r.x, r.y + r.height - b, r.width, b);
    fill(buf, stride, r.x, r.y, b, r.height);
    fill(buf, stride, r.x + r.width - b, r.y, b, r.height);
}

fn fill(buf: &mut [u8], stride: usize, x: u32, y: u32, w: u32, h: u32) {
    for row in y..y + h {
        let start = row as usize * stride + x as usize * 4;
        let (pixels, _) = buf[start..start + w as usize * 4].as_chunks_mut::<4>();
        pixels.fill(WHITE);
    }
}
