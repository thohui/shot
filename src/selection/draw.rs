use super::PixelRect;
use crate::shm::BufferInfo;

const BORDER: i64 = 2;
const WHITE: [u8; 4] = [255; 4];

pub fn dim(pixels: &[u8]) -> Vec<u8> {
    pixels.iter().map(|&c| c / 2).collect()
}

pub fn draw(
    buf: &mut [u8],
    pixels: &[u8],
    dimmed: &[u8],
    info: BufferInfo,
    region: Option<PixelRect>,
) {
    buf.copy_from_slice(dimmed);
    let Some(r) = region else { return };
    let stride = info.stride as usize;
    let (w, h) = (info.width as i64, info.height as i64);

    if let Some(c) = r.clip(w, h) {
        for y in c.y0..c.y1 {
            let start = y as usize * stride + c.x0 as usize * 4;
            let end = y as usize * stride + c.x1 as usize * 4;
            buf[start..end].copy_from_slice(&pixels[start..end]);
        }
    }

    let b = BORDER.min(r.x1 - r.x0).min(r.y1 - r.y0);
    let edges = [
        PixelRect { y1: r.y0 + b, ..r },
        PixelRect { y0: r.y1 - b, ..r },
        PixelRect { x1: r.x0 + b, ..r },
        PixelRect { x0: r.x1 - b, ..r },
    ];
    for edge in edges.into_iter().filter_map(|e| e.clip(w, h)) {
        fill(buf, stride, edge);
    }
}

fn fill(buf: &mut [u8], stride: usize, r: PixelRect) {
    for y in r.y0..r.y1 {
        let start = y as usize * stride + r.x0 as usize * 4;
        let end = y as usize * stride + r.x1 as usize * 4;
        let (pixels, _) = buf[start..end].as_chunks_mut::<4>();
        pixels.fill(WHITE);
    }
}
