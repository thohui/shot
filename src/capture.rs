//! Capturing a monitor with wlr-screencopy into shared memory.

use std::error::Error;

use wayrs_client::protocol::{WlOutput, WlShm};
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::wlr_screencopy_unstable_v1::{
    ZwlrScreencopyFrameV1, ZwlrScreencopyManagerV1, zwlr_screencopy_frame_v1,
};

use crate::shm::{BufferInfo, ShmBuffers};
use crate::{State, dispatch_until};

#[derive(Default)]
pub struct Capture {
    buffer: Option<BufferInfo>,
    status: CaptureStatus,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum CaptureStatus {
    #[default]
    Waiting,
    BufferKnown,
    Ready,
    Failed,
}

pub fn capture_output(
    conn: &mut Connection<State>,
    state: &mut State,
    shm: WlShm,
    manager: ZwlrScreencopyManagerV1,
    output: WlOutput,
) -> Result<(Vec<u8>, BufferInfo), Box<dyn Error>> {
    let frame = manager.capture_output_with_cb(conn, 0, output, on_frame_event); // 0 = no cursor
    dispatch_until(conn, state, |s| s.capture.status != CaptureStatus::Waiting)?;
    if state.capture.status == CaptureStatus::Failed {
        return Err("compositor refused the capture".into());
    }

    let info = state
        .capture
        .buffer
        .ok_or("compositor offered no shared-memory buffer")?;

    let mut buffers = ShmBuffers::new(conn, shm, info, 1)?;
    let (buffer, bytes) = buffers.next_free().ok_or("no free buffer")?;
    frame.copy(conn, buffer);
    dispatch_until(conn, state, |s| {
        matches!(
            s.capture.status,
            CaptureStatus::Ready | CaptureStatus::Failed
        )
    })?;
    if state.capture.status == CaptureStatus::Failed {
        return Err("capture failed while copying".into());
    }

    // perf: copy the pixels out and free the shared memory right away,
    // since we may keep running for a long time to serve the clipboard.
    let pixels = bytes.to_vec();
    frame.destroy(conn);
    buffers.destroy(conn);
    Ok((pixels, info))
}

fn on_frame_event(ctx: EventCtx<State, ZwlrScreencopyFrameV1>) {
    use zwlr_screencopy_frame_v1::Event;

    let capture = &mut ctx.state.capture;
    match ctx.event {
        Event::Buffer(buf) => {
            capture.buffer = Some(BufferInfo {
                format: buf.format,
                width: buf.width,
                height: buf.height,
                stride: buf.stride,
            });
        }
        Event::BufferDone => capture.status = CaptureStatus::BufferKnown,
        Event::Ready(_) => capture.status = CaptureStatus::Ready,
        Event::Failed => capture.status = CaptureStatus::Failed,
        _ => {}
    }
}
