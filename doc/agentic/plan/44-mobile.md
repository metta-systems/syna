# Phase 44 — Mobile feasibility

[ADR 0097](../adr/0097-mobile.md) · [Host plan](../implementation-plan.md)

[Rune](https://github.com/anomalyco/rune) lists both mobile platforms and GPU
rendering. Check Syna independently per platform. Simulator CPU results do
not establish GPU or physical-device support.

1. Drive the existing portable host counter from a retained CPU surface.
   Check dimensions, scale, idle frames, input, suspension and teardown.
2. Package an ARM64 Android activity and an ARM64 iOS Simulator app. Keep
   native glue reusable. Use the same application constructor on both.
3. **Check** launch each, inspect rendered frames, verify a count change
   through the input path and record how to reproduce it. Distinguish
   injected events from physical touches. Check background and resume.
4. Follow up with platform accessibility, text input, clipboard, real devices,
   power and frame measurements, then GPU presentation with CPU fallback.

## CPU feasibility verified on 2026-12-23

[Build and run instructions](../../../examples/host/mobile/README.md)

- Android ARM64, Medium Phone API 37.0. An emulator tap incremented the
  counter. It retained 1 across Home, resume and a wide display resize.
  A second tap after restoring portrait produced 2.
- iPhone 17 Simulator, iOS 26.3. The regular CPU build launched without
  the earlier GPU initialization crash. A separate smoke build injected
  pointer events at the UIKit view and showed 1, then 2 after reactivation.
  Native iOS touch delivery still needs verification.
- Run `cargo test -p host-demo --no-default-features --test mobile` for
  idle frames, input, suspension, resize, invalid buffers and handle lifetime.

The hosts poll display callbacks while active and skip unchanged frames.
They handle one pointer and use an in-memory clipboard. Native text input,
accessibility, clipboard integration, file dialogs, multitouch, device
performance and GPU presentation remain open.

## 44.1 — iOS Metal investigation

Tested 2026-12-23 on the ARM64 iPhone 17 Simulator with iOS 26.3,
wgpu 30.0.2 and Vello 0.12.1. The initial probe used a detached layer.

### Reproducing the failure

1. Create a wgpu surface from a `CAMetalLayer`. Request a compatible adapter.
   The simulator returned `Apple iOS simulator GPU` via Metal and offered
   `Bgra8Unorm`, a format supported by Syna's presentation path.
2. Compare `Limits::default()` against `adapter.limits()` with
   `check_limits_with_fail_fn`. Only `max_inter_stage_shader_variables`
   exceeded the limit. The request for 16 failed with `LimitsExceeded`
   because the adapter exposes 15. Vello's `RenderContext::new_device`
   discards this error and surface creation returns `NoCompatibleDevice`.
3. Request the adapter's limits and draw a filled rectangle into a 64 × 64
   texture. Vello initialized, then wgpu rejected `vello.reduced_buf`.
   The adapter lacks `DownlevelFlags::INDIRECT_EXECUTION`. With only the
   16-to-15 change and Vello's `use_cpu: true`, the same validation failed
   for `vello.segments_buf`. Both paths request indirect buffer usage.
4. With only the 16-to-15 change, upload red and black RGBA pixels and use
   wgpu's `TextureBlitter` to draw into BGRA. Offscreen readback returned
   `[0, 0, 255, 255]` and `[0, 0, 0, 255]`. A separate blit to the layer
   acquired a drawable, submitted and presented successfully. The layer
   was detached from UIKit. This checks submission, not on-screen output.

### Physical iPhone verified on 2026-12-24

A standalone, development-signed diagnostic on an iPhone Air running iOS
27.3.1 used the counter, Syna's Vello rendering code and a UIKit-backed
`CAMetalLayer`. The Apple A19 Pro GPU exposed 31 inter-stage shader
variables, supported indirect execution and passed wgpu's default limits.

- Native taps incremented the counter in both orientations. GPU readback
  changed after each displayed count change.
- With rotation lock off, the drawable resized from 1260 × 2430 to
  2328 × 1200 and back at 3× scale. Frames presented in both orientations.
- At count 4 the portrait image had the same checksum (`43b8a491`) after
  rotation and after UIKit deactivation and reactivation.

UIKit begins laying out the destination size while the visible bounds are
still animating. Stretching the new frame to those bounds distorted the
counter. Centering and clipping at native scale kept the layer at 3×
throughout sampled transitions. The user confirmed the visual fix on the
phone. The reusable CPU view uses the same content mode.

### Reusable iOS host

The iOS host selects Metal per view and retries on CPU if initialization
or rendering returns an error. It allocates CPU pixels only on fallback.
A skipped drawable leaves the frame pending without acknowledging it.
The simulator reported missing indirect execution and displayed count 1
after the smoke fixture sent a press and release. A focused host test
checks frame retry and CPU handoff after input without remounting.

On 2026-12-24 the signed counter using the integrated host launched on
the iPhone Air and logged `Syna Metal presented 1260x2430 at 3x`. This
confirms first-frame presentation through the reusable Metal path.

Use the [mobile recipes](../../../examples/host/mobile/README.md) to repeat
the simulator and device checks. Compare CPU and Metal frame times and
power on the same hardware before drawing performance conclusions.

### Markdown reader on iOS

On 2026-12-24 the existing ECS reader opened the bundled sample through
the shared iOS host. The iPhone Air presented its first Metal frame at
1260 × 2430. The iPhone 17 Simulator displayed the compact reader through
CPU fallback. The host test `mobile_pan_scrolls_the_compact_reader_and_returns_to_the_top`
compares rendered pixels before scrolling, after a 320-point scroll and
after returning to the top. It exercises the portable event path. Native
keyboard input, inertia and file access remain open.
