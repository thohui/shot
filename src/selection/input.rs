use wayrs_client::protocol::{WlKeyboard, WlPointer, WlSeat, wl_keyboard, wl_pointer};
use wayrs_client::{Connection, EventCtx};
use wayrs_protocols::cursor_shape_v1::{
    WpCursorShapeDeviceV1, WpCursorShapeManagerV1, wp_cursor_shape_device_v1,
};

use super::{Region, Status};
use crate::State;

const BTN_LEFT: u32 = 0x110; // linux/input-event-codes.h
const KEY_ESC: u32 = 1;

pub struct Input {
    pointer: WlPointer,
    keyboard: WlKeyboard,
    cursor_device: Option<WpCursorShapeDeviceV1>,
}

impl Input {
    pub fn new(conn: &mut Connection<State>, seat: WlSeat) -> Self {
        let pointer = seat.get_pointer(conn);
        let keyboard = seat.get_keyboard_with_cb(conn, on_keyboard_event);

        let cursor_shape: Option<WpCursorShapeManagerV1> = conn.bind_singleton(1).ok();
        let cursor_device = cursor_shape.map(|m| m.get_pointer(conn, pointer));

        // the pointer callback needs the cursor device, which needs the pointer.
        conn.set_callback_for(pointer, move |ctx| on_pointer_event(ctx, cursor_device));

        Self {
            pointer,
            keyboard,
            cursor_device,
        }
    }

    pub fn release(self, conn: &mut Connection<State>) {
        if let Some(device) = self.cursor_device {
            device.destroy(conn);
        }
        self.pointer.release(conn);
        self.keyboard.release(conn);
    }
}

fn on_pointer_event(ctx: EventCtx<State, WlPointer>, cursor: Option<WpCursorShapeDeviceV1>) {
    let sel = &mut ctx.state.selection;
    match ctx.event {
        wl_pointer::Event::Enter(args) => {
            sel.pointer = sel.to_pixels(args.surface_x.as_f64(), args.surface_y.as_f64());
            if let Some(device) = cursor {
                use wp_cursor_shape_device_v1::Shape;
                device.set_shape(ctx.conn, args.serial, Shape::Crosshair);
            }
        }
        wl_pointer::Event::Motion(args) => {
            sel.pointer = sel.to_pixels(args.surface_x.as_f64(), args.surface_y.as_f64());
            if sel.drag_start.is_some() {
                sel.dirty = true;
            }
        }
        wl_pointer::Event::Button(args) if args.button == BTN_LEFT => match args.state {
            wl_pointer::ButtonState::Pressed => {
                sel.drag_start = Some(sel.pointer);
                sel.dirty = true;
            }
            wl_pointer::ButtonState::Released => match sel.region() {
                Some(
                    r @ Region {
                        width: 1..,
                        height: 1..,
                        ..
                    },
                ) => sel.status = Status::Done(r),
                // reset if the drag didn't move
                _ => {
                    sel.drag_start = None;
                    sel.dirty = true;
                }
            },
            _ => {}
        },
        _ => {}
    }
}

fn on_keyboard_event(ctx: EventCtx<State, WlKeyboard>) {
    if let wl_keyboard::Event::Key(args) = ctx.event
        && args.key == KEY_ESC
        && args.state == wl_keyboard::KeyState::Pressed
    {
        ctx.state.selection.status = Status::Cancelled;
    }
}
