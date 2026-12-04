use std::error::Error;
use std::fs::File;
use std::io::Write;

use nix::unistd::{ForkResult, fork, setsid};
use wayrs_client::protocol::WlSeat;
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::ext_data_control_v1::{
    ExtDataControlManagerV1, ExtDataControlSourceV1, ext_data_control_source_v1,
};

use crate::{State, dispatch_until};

pub const PNG_MIME: &str = "image/png";

#[derive(Default)]
pub struct Clipboard {
    content: Vec<u8>,
    cancelled: bool,
}

pub fn serve_png(
    conn: &mut Connection<State>,
    state: &mut State,
    manager: ExtDataControlManagerV1,
    seat: WlSeat,
    png: Vec<u8>,
) -> Result<(), Box<dyn Error>> {
    state.clipboard.content = png;

    let device = manager.get_data_device(conn, seat);
    let source = manager.create_data_source_with_cb(conn, on_source_event);
    source.offer(conn, c"image/png".into());
    device.set_selection(conn, Some(source));
    conn.blocking_roundtrip()?;

    // shot needs to be running in the background until the content gets pasted.
    // SAFETY: single threaded
    match unsafe { fork()? } {
        ForkResult::Parent { .. } => std::process::exit(0),
        ForkResult::Child => {
            setsid()?;
        }
    }

    dispatch_until(conn, state, |s| s.clipboard.cancelled)?;
    Ok(())
}

fn on_source_event(ctx: EventCtx<State, ExtDataControlSourceV1>) {
    match ctx.event {
        ext_data_control_source_v1::Event::Send(args) => {
            if args.mime_type.to_bytes() == PNG_MIME.as_bytes() {
                _ = File::from(args.fd).write_all(&ctx.state.clipboard.content);
            }
        }
        ext_data_control_source_v1::Event::Cancelled => ctx.state.clipboard.cancelled = true,
        _ => {}
    }
}
