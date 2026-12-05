use std::error::Error;

use wayrs_client::global::GlobalExt;
use wayrs_client::protocol::WlOutput;
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::xdg_output_unstable_v1::{ZxdgOutputManagerV1, ZxdgOutputV1, zxdg_output_v1};

use crate::State;
use crate::selection::{PixelRect, Rect};
use crate::shm::BufferInfo;

/// A monitor and its place in the layout.
#[derive(Clone, Copy)]
pub struct Output {
    pub wl: WlOutput,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// A captured monitor.
pub struct Screen {
    pub output: Output,
    pub pixels: Vec<u8>,
    pub info: BufferInfo,
}

impl Screen {
    /// Buffer pixels per logical unit.
    pub fn scale(&self) -> f64 {
        self.info.width as f64 / self.output.width as f64
    }

    /// The rect in buffer pixels.
    pub fn to_pixels(&self, rect: Rect) -> PixelRect {
        let s = self.scale();
        let px = |v: f64, origin: i32| ((v - origin as f64) * s).round() as i64;
        PixelRect {
            x0: px(rect.x, self.output.x),
            y0: px(rect.y, self.output.y),
            x1: px(rect.x + rect.width, self.output.x),
            y1: px(rect.y + rect.height, self.output.y),
        }
    }

    /// The rect in buffer pixels, clipped to the screen.
    pub fn visible(&self, rect: Rect) -> Option<PixelRect> {
        self.to_pixels(rect)
            .clip(self.info.width as i64, self.info.height as i64)
    }
}

pub fn bind_all(conn: &mut Connection<State>) -> Result<Vec<WlOutput>, Box<dyn Error>> {
    let globals: Vec<_> = conn
        .globals()
        .iter()
        .filter(|g| g.is::<WlOutput>())
        .cloned()
        .collect();
    if globals.is_empty() {
        return Err("no monitors found".into());
    }
    Ok(globals
        .iter()
        .map(|g| g.bind(conn, 1..=4))
        .collect::<Result<_, _>>()?)
}

/// Gets the position and size of every output.
pub fn layout(
    conn: &mut Connection<State>,
    state: &mut State,
    outputs: &[WlOutput],
) -> Result<Vec<Output>, Box<dyn Error>> {
    let manager: ZxdgOutputManagerV1 = conn.bind_singleton(1..=3)?;
    state.outputs = outputs
        .iter()
        .map(|&wl| Output {
            wl,
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        })
        .collect();
    let xdg_outputs: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, &wl)| {
            manager.get_xdg_output_with_cb(conn, wl, move |ctx| on_xdg_output_event(ctx, i))
        })
        .collect();
    conn.blocking_roundtrip()?;
    conn.dispatch_events(state);

    for xdg_output in xdg_outputs {
        xdg_output.destroy(conn);
    }
    manager.destroy(conn);
    Ok(std::mem::take(&mut state.outputs))
}

fn on_xdg_output_event(ctx: EventCtx<State, ZxdgOutputV1>, i: usize) {
    let output = &mut ctx.state.outputs[i];
    match ctx.event {
        zxdg_output_v1::Event::LogicalPosition(args) => (output.x, output.y) = (args.x, args.y),
        zxdg_output_v1::Event::LogicalSize(args) => {
            (output.width, output.height) = (args.width, args.height)
        }
        _ => {}
    }
}
