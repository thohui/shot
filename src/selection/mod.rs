mod draw;
mod input;
mod overlay;

use std::error::Error;

use wayrs_client::Connection;
use wayrs_client::protocol::{WlOutput, WlSeat, WlShm, wl_shm};

use crate::shm::{BufferInfo, ShmBuffers};
use crate::{State, dispatch_once};
use input::Input;
use overlay::Overlay;

/// A rectangle in buffer pixels.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    fn from_corners(a: (u32, u32), b: (u32, u32)) -> Self {
        Region {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            width: a.0.abs_diff(b.0),
            height: a.1.abs_diff(b.1),
        }
    }
}

#[derive(Default, Clone, Copy)]
enum Status {
    #[default]
    Selecting,
    Done(Region),
    Cancelled,
}

#[derive(Default)]
pub struct Selection {
    status: Status,
    logical_size: Option<(u32, u32)>,
    scale: f64, // buffer pixels per logical unit
    size: (u32, u32),
    pointer: (u32, u32),
    drag_start: Option<(u32, u32)>,
    dirty: bool,
    frame_pending: bool,
}

impl Selection {
    fn region(&self) -> Option<Region> {
        Some(Region::from_corners(self.drag_start?, self.pointer))
    }

    /// Pointer events are in logical coordinates.
    fn to_pixels(&self, x: f64, y: f64) -> (u32, u32) {
        let px = |v: f64, max: u32| ((v * self.scale).round() as u32).min(max);
        (px(x, self.size.0), px(y, self.size.1))
    }
}

pub fn select_region(
    conn: &mut Connection<State>,
    state: &mut State,
    shm: WlShm,
    seat: WlSeat,
    output: WlOutput,
    pixels: &[u8],
    info: BufferInfo,
) -> Result<Option<Region>, Box<dyn Error>> {
    let Some(overlay) = Overlay::new(conn, state, output)? else {
        return Ok(None);
    };
    let sel = &mut state.selection;
    sel.size = (info.width, info.height);
    sel.scale = info.width as f64 / sel.logical_size.map_or(info.width, |s| s.0) as f64;

    let overlay_info = BufferInfo {
        format: wl_shm::Format::Xrgb8888,
        ..info
    };
    let mut buffers = ShmBuffers::new(conn, shm, overlay_info, 2)?;
    let input = Input::new(conn, seat);
    let dimmed = draw::dim(pixels);

    state.selection.dirty = true;
    while matches!(state.selection.status, Status::Selecting) {
        let sel = &mut state.selection;
        if sel.dirty
            && !sel.frame_pending
            && let Some((buffer, bytes)) = buffers.next_free()
        {
            draw::draw(bytes, pixels, &dimmed, info, sel.region());
            sel.frame_pending = true;
            sel.dirty = false;
            overlay.present(conn, buffer);
        }
        dispatch_once(conn, state)?;
    }

    input.release(conn);
    overlay.destroy(conn);
    buffers.destroy(conn);
    conn.blocking_roundtrip()?;

    Ok(match state.selection.status {
        Status::Done(region) => Some(region),
        _ => None,
    })
}
