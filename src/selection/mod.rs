mod draw;
mod input;
mod overlay;

use std::error::Error;

use wayrs_client::Connection;
use wayrs_client::object::{ObjectId, Proxy};
use wayrs_client::protocol::{WlSeat, WlShm, WlSurface, wl_shm};

use crate::output::Screen;
use crate::shm::{BufferInfo, ShmBuffers};
use crate::{State, dispatch_once};
use input::Input;

/// A rectangle in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A rectangle in buffer pixels.
#[derive(Clone, Copy, Debug)]
pub struct PixelRect {
    pub x0: i64,
    pub y0: i64,
    pub x1: i64,
    pub y1: i64,
}

impl PixelRect {
    pub fn clip(self, width: i64, height: i64) -> Option<Self> {
        let r = PixelRect {
            x0: self.x0.max(0),
            y0: self.y0.max(0),
            x1: self.x1.min(width),
            y1: self.y1.min(height),
        };
        (r.x0 < r.x1 && r.y0 < r.y1).then_some(r)
    }
}

#[derive(Default, Clone, Copy)]
enum Status {
    #[default]
    Selecting,
    Done(Rect),
    Cancelled,
}

#[derive(Default)]
pub struct Selection {
    status: Status,
    surfaces: Vec<Surface>,
    pointer_origin: (f64, f64), // output the pointer is on
    pointer: (f64, f64),
    drag_start: Option<(f64, f64)>,
}

struct Surface {
    wl: WlSurface,
    origin: (f64, f64),
    size: Option<(u32, u32)>, // logical
    dirty: bool,
    frame_pending: bool,
}

impl Selection {
    fn region(&self) -> Option<Rect> {
        let (a, b) = (self.drag_start?, self.pointer);
        Some(Rect {
            x: a.0.min(b.0),
            y: a.1.min(b.1),
            width: (a.0 - b.0).abs(),
            height: (a.1 - b.1).abs(),
        })
    }

    fn redraw(&mut self) {
        for surface in &mut self.surfaces {
            surface.dirty = true;
        }
    }

    fn enter(&mut self, surface: ObjectId, x: f64, y: f64) {
        if let Some(s) = self.surfaces.iter().find(|s| s.wl.id() == surface) {
            self.pointer_origin = s.origin;
        }
        self.motion(x, y);
    }

    /// Pointer events are relative to the surface.
    fn motion(&mut self, x: f64, y: f64) {
        self.pointer = (self.pointer_origin.0 + x, self.pointer_origin.1 + y);
    }
}

pub fn select_region(
    conn: &mut Connection<State>,
    state: &mut State,
    shm: WlShm,
    seat: WlSeat,
    screens: &[Screen],
) -> Result<Option<Rect>, Box<dyn Error>> {
    let outputs: Vec<_> = screens.iter().map(|s| s.output).collect();
    let Some(overlays) = overlay::create_all(conn, state, &outputs)? else {
        return Ok(None);
    };

    let mut buffers = Vec::new();
    for screen in screens {
        let info = BufferInfo {
            format: wl_shm::Format::Xrgb8888,
            ..screen.info
        };
        buffers.push(ShmBuffers::new(conn, shm, info, 2)?);
    }
    let dimmed: Vec<_> = screens.iter().map(|s| draw::dim(&s.pixels)).collect();
    let input = Input::new(conn, seat);

    state.selection.redraw();
    while matches!(state.selection.status, Status::Selecting) {
        let region = state.selection.region();
        for (i, screen) in screens.iter().enumerate() {
            let surface = &mut state.selection.surfaces[i];
            if surface.dirty
                && !surface.frame_pending
                && let Some(size) = surface.size
                && let Some((buffer, bytes)) = buffers[i].next_free()
            {
                let r = region.map(|r| screen.to_pixels(r));
                draw::draw(bytes, &screen.pixels, &dimmed[i], screen.info, r);
                surface.frame_pending = true;
                surface.dirty = false;
                overlays[i].present(conn, buffer, size, i);
            }
        }
        dispatch_once(conn, state)?;
    }

    input.release(conn);
    for overlay in overlays {
        overlay.destroy(conn);
    }
    for b in buffers {
        b.destroy(conn);
    }
    conn.blocking_roundtrip()?;

    Ok(match state.selection.status {
        Status::Done(rect) => Some(rect),
        _ => None,
    })
}
