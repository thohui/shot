//! Fullscreen surface on the overlay layer that grabs the keyboard.

use std::error::Error;

use wayrs_client::protocol::{WlBuffer, WlCompositor, WlOutput, WlSurface};
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::viewporter::{WpViewport, WpViewporter};
use wayrs_protocols::wlr_layer_shell_unstable_v1::{
    ZwlrLayerShellV1, ZwlrLayerSurfaceV1, zwlr_layer_shell_v1, zwlr_layer_surface_v1,
};

use super::Status;
use crate::{State, dispatch_until};

pub struct Overlay {
    surface: WlSurface,
    layer_surface: ZwlrLayerSurfaceV1,
    viewport: WpViewport,
}

impl Overlay {
    /// Returns `None` if the compositor closed it right away.
    pub fn new(
        conn: &mut Connection<State>,
        state: &mut State,
        output: WlOutput,
    ) -> Result<Option<Self>, Box<dyn Error>> {
        let compositor: WlCompositor = conn.bind_singleton(4..=6)?;
        let layer_shell: ZwlrLayerShellV1 = conn.bind_singleton(1..=4)?;
        let viewporter: WpViewporter = conn.bind_singleton(1)?;

        let surface = compositor.create_surface(conn);
        let layer_surface = layer_shell.get_layer_surface_with_cb(
            conn,
            surface,
            Some(output),
            zwlr_layer_shell_v1::Layer::Overlay,
            c"shot-selection".into(),
            on_layer_surface_event,
        );
        use zwlr_layer_surface_v1::{Anchor, KeyboardInteractivity};
        layer_surface.set_anchor(
            conn,
            Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
        );
        layer_surface.set_exclusive_zone(conn, -1); // cover panels too
        layer_surface.set_keyboard_interactivity(conn, KeyboardInteractivity::Exclusive);
        surface.commit(conn); // commit without a buffer: asks the compositor for a size

        dispatch_until(conn, state, |s| {
            s.selection.logical_size.is_some() || matches!(s.selection.status, Status::Cancelled)
        })?;
        let Some((width, height)) = state.selection.logical_size else {
            layer_surface.destroy(conn);
            surface.destroy(conn);
            return Ok(None);
        };

        // Buffers are full resolution; the viewport scales them (fractional scaling).
        let viewport = viewporter.get_viewport(conn, surface);
        viewport.set_destination(conn, width as i32, height as i32);

        Ok(Some(Self {
            surface,
            layer_surface,
            viewport,
        }))
    }

    pub fn present(&self, conn: &mut Connection<State>, buffer: WlBuffer) {
        self.surface.attach(conn, Some(buffer), 0, 0);
        self.surface.damage_buffer(conn, 0, 0, i32::MAX, i32::MAX);
        self.surface
            .frame_with_cb(conn, |ctx| ctx.state.selection.frame_pending = false);
        self.surface.commit(conn);
    }

    pub fn destroy(self, conn: &mut Connection<State>) {
        self.viewport.destroy(conn);
        self.layer_surface.destroy(conn);
        self.surface.destroy(conn);
    }
}

fn on_layer_surface_event(ctx: EventCtx<State, ZwlrLayerSurfaceV1>) {
    match ctx.event {
        zwlr_layer_surface_v1::Event::Configure(args) => {
            ctx.proxy.ack_configure(ctx.conn, args.serial);
            ctx.state.selection.logical_size = Some((args.width, args.height));
        }
        zwlr_layer_surface_v1::Event::Closed => ctx.state.selection.status = Status::Cancelled,
        _ => {}
    }
}
