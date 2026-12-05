# shot

A small screenshot tool for Wayland that copies the result to the clipboard as PNG, based on [wayrs](https://github.com/MaxVerevkin/wayrs).

This is more of a learning project to get myself familiar with the wayland internals.

## Usage

```sh
shot          # create a screenshot of the whole monitor and copy it to the clipboard
shot -s       # select a region first and copy it to the clipboard
```

## Installation

```sh
cargo install --path . 
```

## Wayland Protocols used

- `wl_shm`: shared memory buffers
- `wl_output`: the monitor to capture
- `wl_compositor`: the overlay surface
- `wl_seat`: pointer and keyboard input
- `zwlr_screencopy_manager_v1`: capturing the screen
- `zwlr_layer_shell_v1`: the fullscreen selection overlay
- `wp_viewporter`: fractional scaling for the overlay
- `wp_cursor_shape_manager_v1`: crosshair cursor
- `ext_data_control_manager_v1`: the clipboard
