# Pen and touch prototype

1. Preserve pointer kind, identity and optional pen axes through host events,
   widget routing and headless injection. Separate hover capability from ID.
2. Translate desktop touch and browser pointer samples. Retain the existing
   mobile single-contact bridge until device testing.
3. Build a desktop ink pad and replay synthetic pen input through the same
   code as live input. Test pressure-only changes, tilt, eraser, capture,
   cancellation, simultaneous touch and hover on release.
4. Verify on the Framework touchscreen and later on the OnePlus Pad.
   Android tool types and history, predicted samples, palm rejection,
   PDF ink persistence and Vesper digitizers remain follow-ups.

See [ADR 0105](../adr/0105-pointer-input.md).

## Reproduction

Run `cargo run -p pen-demo` to see the synthetic stroke. Pressure sets
the width. The orange line shows the two tilt axes. Space clears the pad
and replays the stroke. Backspace clears it. Draw with a mouse or touch
during playback to interrupt it. The eraser paints the paper color.

On the Framework laptop, try two fingers, lift one and keep drawing with
the other. Check that the contacts do not join and focus loss stops both.
The desktop adapter uses winit touch IDs and normalized force when supplied.
It cannot distinguish a pen delivered as a touch or mouse. The web adapter
reads browser Pointer Events, including browser defaults for unsupported
axes. Real device measurements remain unverified.

Run `cargo test -p syna-input -p syna-host-winit -p pen-demo` to replay
stationary pressure, orientation, hover, multi-contact cancellation,
eraser and CPU raster checks without opening a window. The desktop demo
keeps one layer per segment for short experiments. It does not persist ink.

## Pointer completion

1. Track hover per pointer, preserve the latest-pointer query and associate
   tooltip capture checks with the pointer that requested help.
2. Carry contact dimensions and timestamped movement through the existing
   dispatcher. Verify simultaneous contacts, pressure-only samples, cancellation
   and ordered replay without requiring a digitizer.
3. Exercise the browser path and scripted headless inputs. Keep predictions,
   gestures, native mobile bridges and ink storage separate.

The [headless replay guide](../../../crates/syna-host-headless/README.md#pointer-replay)
documents the KDL format. Run `cargo test -p syna-host-headless -p pen-demo`
to check sample order, timestamps, contact geometry, capture and cancellation.
Browser coalescing requires testing on a device that reports historical moves.
