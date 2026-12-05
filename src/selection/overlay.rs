use std::error::Error;

use wayrs_client::protocol::{WlBuffer, WlCompositor, WlSurface};
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::viewporter::{WpViewport, WpViewporter};
use wayrs_protocols::wlr_layer_shell_unstable_v1::{
    ZwlrLayerShellV1, ZwlrLayerSurfaceV1, zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};

use super::{Status, Surface};
use crate::output::Output;
use crate::{State, dispatch_until};

pub struct Overlay {
    surface: WlSurface,
    layer_surface: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
}

/// Creates an overlay on every output.
pub fn create_all(
    conn: &mut Connection<State>,
    state: &mut State,
    outputs: &[Output],
) -> Result<Option<Vec<Overlay>>, Box<dyn Error>> {
    let compositor: WlCompositor = conn.bind_singleton(4..=6)?;
    let layer_shell: ZwlrLayerShellV1 = conn.bind_singleton(1..=4)?;
    let viewporter: WpViewporter = conn.bind_singleton(1)?;

    let overlays: Vec<_> = outputs
        .iter()
        .enumerate()
        .map(|(i, output)| {
            let overlay = Overlay::new(conn, compositor, layer_shell, viewporter, output, i);
            state.selection.surfaces.push(Surface {
                wl: overlay.surface,
                origin: (output.x as f64, output.y as f64),
                size: None,
                dirty: false,
                frame_pending: false,
            });
            overlay
        })
        .collect();

    dispatch_until(conn, state, |s| {
        s.selection.surfaces.iter().all(|s| s.size.is_some())
            || matches!(s.selection.status, Status::Cancelled)
    })?;
    if matches!(state.selection.status, Status::Cancelled) {
        for overlay in overlays {
            overlay.destroy(conn);
        }
        return Ok(None);
    }
    Ok(Some(overlays))
}

impl Overlay {
    fn new(
        conn: &mut Connection<State>,
        compositor: WlCompositor,
        layer_shell: ZwlrLayerShellV1,
        viewporter: WpViewporter,
        output: &Output,
        i: usize,
    ) -> Self {
        let surface = compositor.create_surface(conn);
        let layer_surface = layer_shell.get_layer_surface_with_cb(
            conn,
            surface,
            Some(output.wl),
            zwlr_layer_shell_v1::Layer::Overlay,
            c"shot-selection".into(),
            move |ctx| on_layer_surface_event(ctx, i),
        );
        use zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
        layer_surface.set_anchor(
            conn,
            Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        );
        layer_surface.set_exclusive_zone(conn, -1); // cover panels too
        layer_surface.set_keyboard_interactivity(conn, KeyboardInteractivity::Exclusive);
        surface.commit(conn); // commit without a buffer: asks the compositor for a size

        // Buffers are full resolution; the viewport scales them (fractional scaling).
        let viewport = viewporter.get_viewport(conn, surface);

        Self {
            surface,
            layer_surface,
            viewport,
        }
    }

    pub fn present(
        &self,
        conn: &mut Connection<State>,
        buffer: WlBuffer,
        size: (u32, u32),
        i: usize,
    ) {
        self.viewport
            .set_destination(conn, size.0 as i32, size.1 as i32);
        self.surface.attach(conn, Some(buffer), 0, 0);
        self.surface.damage_buffer(conn, 0, 0, i32::MAX, i32::MAX);
        self.surface.frame_with_cb(conn, move |ctx| {
            ctx.state.selection.surfaces[i].frame_pending = false
        });
        self.surface.commit(conn);
    }

    pub fn destroy(self, conn: &mut Connection<State>) {
        self.viewport.destroy(conn);
        self.layer_surface.destroy(conn);
        self.surface.destroy(conn);
    }
}

fn on_layer_surface_event(ctx: EventCtx<State, ZwlrLayerSurfaceV1>, i: usize) {
    match ctx.event {
        zwlr_layer_surface_v1::Event::Configure(args) => {
            ctx.proxy.ack_configure(ctx.conn, args.serial);
            let surface = &mut ctx.state.selection.surfaces[i];
            surface.size = Some((args.width, args.height));
            surface.dirty = true;
        }
        zwlr_layer_surface_v1::Event::Closed => ctx.state.selection.status = Status::Cancelled,
        _ => {}
    }
}
