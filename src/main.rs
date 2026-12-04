mod capture;
mod clipboard;
mod pixels;
mod selection;
mod shm;

use wayrs_client::protocol::{WlOutput, WlSeat, WlShm};
use wayrs_client::{Connection, IoMode};
use wayrs_protocols::ext_data_control_v1::ExtDataControlManagerV1;
use wayrs_protocols::wlr_screencopy_unstable_v1::ZwlrScreencopyManagerV1;

/// Take a screenshot and copy it to the clipboard as PNG.
#[derive(argh::FromArgs)]
struct Args {
    /// select a region with the mouse first (Esc to cancel)
    #[argh(switch, short = 's')]
    selection: bool,
}

#[derive(Default)]
struct State {
    capture: capture::Capture,
    selection: selection::Selection,
    clipboard: clipboard::Clipboard,
}

fn dispatch_until<D>(
    conn: &mut Connection<D>,
    state: &mut D,
    done: impl Fn(&D) -> bool,
) -> std::io::Result<()> {
    loop {
        conn.flush(IoMode::Blocking)?;
        if done(state) {
            return Ok(());
        }
        conn.recv_events(IoMode::Blocking)?;
        conn.dispatch_events(state);
    }
}

fn dispatch_once<D>(conn: &mut Connection<D>, state: &mut D) -> std::io::Result<()> {
    conn.flush(IoMode::Blocking)?;
    conn.recv_events(IoMode::Blocking)?;
    conn.dispatch_events(state);
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Args = argh::from_env();

    let mut conn = Connection::<State>::connect()?;
    conn.blocking_roundtrip()?; // receive globals

    let shm: WlShm = conn.bind_singleton(1)?;
    let screencopy: ZwlrScreencopyManagerV1 = conn.bind_singleton(3)?;
    let output: WlOutput = conn.bind_singleton(1..=4)?; // monitor
    let seat: WlSeat = conn.bind_singleton(3..=5)?; // v3+ for releasing pointer/keyboard
    let data_control: ExtDataControlManagerV1 = conn.bind_singleton(1)?;

    let mut state = State::default();

    let (pixels, info) = capture::capture_output(&mut conn, &mut state, shm, screencopy, output)?;

    let png = if args.selection {
        let Some(region) =
            selection::select_region(&mut conn, &mut state, shm, seat, output, &pixels, info)?
        else {
            println!("selection cancelled");
            return Ok(());
        };
        let (cropped, cropped_info) = pixels::crop(&pixels, info, region);
        pixels::encode_png(&cropped, cropped_info)?
    } else {
        pixels::encode_png(&pixels, info)?
    };

    clipboard::serve_png(&mut conn, &mut state, data_control, seat, png)
}
