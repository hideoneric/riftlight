# Patched gpui 0.2.2

This is gpui 0.2.2 from crates.io with one change to the Windows backend.
The root `Cargo.toml` applies it with `[patch.crates-io]`. The `examples/`
and `tests/` folders of the crate are left out, and their `[[example]]` and
`[[test]]` entries are removed from `Cargo.toml`. Nothing else differs from
the published crate.

## The problem

On Windows, gpui runs a thread that waits for every vblank and then calls
`RedrawWindow` on every window. Each call wakes the UI thread with a
`WM_PAINT`, which runs gpui's frame callback. When nothing changed, the
callback does nothing, but the wakeups alone kept an idle Riftlight window
at about 1% of a core on a 180 Hz monitor (about 74 us of UI thread time
per vblank). The vsync thread itself used another 0.3%.

## The change

Windows ask for frames, and the vsync thread sleeps while nobody has asked.

- `src/platform/windows/vsync.rs`: `request_vsync()` sets a flag and wakes
  the vsync thread if it was idle. `wait_for_frame_request()` is called by
  the vsync thread; it returns at once when the flag is set, else parks the
  thread for at most one second (`VSYNC_IDLE_TIMEOUT`).
- `src/platform/windows/platform.rs`: the vsync thread waits for a request
  before it waits for the vblank and redraws. It still checks for a lost
  GPU device and for the end of the app at least once a second.
- `src/platform.rs`: a no-op `request_vsync()` for the other platforms.
- `src/window.rs`: `request_vsync()` is called wherever gpui marks a window
  as needing a frame: `WindowInvalidator::invalidate_view` and
  `set_dirty(true)` (every `cx.notify()` and `window.refresh()` go through
  these), a new window, `on_next_frame` (and so `request_animation_frame`),
  `dispatch_event` (input keeps frames coming for one second, as before),
  and at the end of a frame that still needs a present or is still dirty.

Every changed spot has a comment starting with "Riftlight patch". Frames
the OS asks for (`WM_PAINT` after a resize, uncovering the window) are not
affected: they never went through the vsync thread.

## Results

Measured with `rl-bench app` on Windows 11, Ryzen 9 5950X, 180 Hz monitor,
demo mode on the home page: idle CPU went from about 1.0% to under 0.1%
of one core, and the home page draws 3 frames in 25 s (all during startup)
instead of being checked 180 times a second.

## Updating gpui

When moving to a newer gpui, first check whether its Windows vsync thread
still redraws every window on every vblank. If it does, copy the new crate
here and apply the same calls (search for "Riftlight patch"). If it does
not, delete this folder and the `gpui` line under `[patch.crates-io]`.
