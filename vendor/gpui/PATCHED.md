# Patched gpui 0.2.2

This is gpui 0.2.2 from crates.io with five changes: Windows idle CPU
(the vsync thread), browser-like wheel scrolling, shaped text kept
across frames, the alignment of wrapped lines, and a public
`DispatchEventResult`. The root `Cargo.toml` applies it with `[patch.crates-io]`.
The `examples/` and `tests/` folders of the crate are left out, and their
`[[example]]` and `[[test]]` entries are removed from `Cargo.toml`. Nothing
else differs from the published crate.

## Wheel scrolling

Stock gpui jumps a scroll area three text lines (about 63 px in Riftlight)
per wheel step, and every scroll area under the mouse moves at once, so
an inner list and the page scrolled together. The wheel handler lives in
`src/elements/div.rs`.

- `SmoothScroll` uses a critically damped spring in
  `src/elements/div/wheel_motion.rs`. Further wheel steps keep the current
  velocity. Reversing direction drops that velocity. Pixel deltas and
  line fractions (touchpads) move directly unless an animation is running.
  `ScrollHandle::set_offset`
  and the new `ScrollHandle::stop_wheel_scroll` end the animation, and so
  does any other change of the offset (scroll to an item).
- On Windows a line is 100/3 px, as in Chrome and Edge, so one step with
  the default three lines is 100 px. Other platforms keep the line height.
- Only the innermost area that can still move in that direction takes a
  step. An area at its end leaves the step to the area around it. A scroll
  area that takes a step stops the event, so `on_scroll_wheel` listeners
  on elements around it no longer see it (stock gpui let every wheel
  event bubble on).
- `wheel_latch`: steps less than 500 ms apart stay on the area that took
  the last one while it is under the mouse, as browsers do, so a list
  that moves under the mouse while the page scrolls does not take over.

### Drawing wheel frames

At 180 Hz the app has 5.56 ms to draw each frame. Laying out a whole
profile takes longer. During a wheel animation, `src/window/scroll.rs`
records the scroll area's children up to 1536 px beyond the viewport on
each side. When only the offset changes, `src/scene.rs` replays the
drawing commands with a whole device pixel translation and clips them
to the viewport. The window moves the hitboxes with the content.

A scrollbar is drawn outside the children. `Window::paint_scroll_thumb`
marks its thumb, so a replayed frame moves it along with the content.
`Window::drag_scroll` replays frames in the same way while the thumb is
dragged; `ScrollHandle::end_drag` ends that.

The window lays out the view again when the recording runs out, another
view changes, a popup needs deferred drawing, or the motion ends. A
virtual list can call `Window::limit_scroll_replay` during prepaint to
keep unbuilt rows out of view. The champion stats table does this.

On Windows, `src/platform/windows/events.rs` validates the paint region
before drawing so a new frame request during the draw stays pending.

The workspace does not run tests inside vendored crates. To check motion
at different refresh rates and direction changes, compile
`src/elements/div/wheel_motion.rs` with `rustc --edition 2024 --test`
and run the resulting test binary.

## Windows idle CPU

### The problem

On Windows, gpui runs a thread that waits for every vblank and then calls
`RedrawWindow` on every window. Each call wakes the UI thread with a
`WM_PAINT`, which runs gpui's frame callback. When nothing changed, the
callback does nothing, but the wakeups alone kept an idle Riftlight window
at about 1% of a core on a 180 Hz monitor (about 74 us of UI thread time
per vblank). The vsync thread itself used another 0.3%.

### The change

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

### Results

Measured with `rl-bench app` on Windows 11, Ryzen 9 5950X, 180 Hz monitor,
demo mode on the home page: idle CPU went from about 1.0% to under 0.1%
of one core, and the home page draws 3 frames in 25 s (all during startup)
instead of being checked 180 times a second.

## Shaped lines kept across frames

### The problem

`LineLayoutCache` (`src/text_system/line_layout.rs`) keeps only the lines
of the current and the previous frame. A page that was not drawn in the
previous frame has all its text shaped again (DirectWrite on Windows) when
it comes back. On a page switch this took several milliseconds per page.

### The change

`LineLayoutCache` has a third map, `retained`. `finish_frame` moves the
lines that the finished frame did not reuse into it, and `layout_line`
looks there when a line is in neither frame. The map holds at most
`RETAINED_LINES` (16,384) lines; when a frame would push it past that, it
is cleared first. Wrapped lines still compute their wrap points again,
but they shape their text through `layout_line`, so they use the kept
lines too.

## Alignment of wrapped lines

Stock gpui counts the space at a wrap point as part of the line's width, so
every centered line but the last sat about 2px too far left, and right
aligned lines ended early. `aligned_origin_x` in `src/text_system/line.rs`
leaves those spaces out. It gets the line's text to find them.

## Public `DispatchEventResult`

`Window::dispatch_event` is public, but stock gpui keeps its return type
private, so an application cannot call it. The type is public here
(`src/window.rs`). The overlay windows use it to pass on the mouse moves
they miss while clicks go through them (`crates/app/src/overlay/mouse.rs`).

## Updating gpui

When moving to a newer gpui, copy the new crate here and apply the
changes again (search for "Riftlight patch"). Drop the vsync change if the
Windows vsync thread no longer redraws every window on every vblank, the
wheel change if gpui eases wheel steps itself, the text change if
`LineLayoutCache` keeps lines longer than two frames, the alignment
change if gpui trims wrapped lines itself, and the `DispatchEventResult`
change if the type is public. Once none is needed,
delete this folder and the `gpui` line under `[patch.crates-io]`.
