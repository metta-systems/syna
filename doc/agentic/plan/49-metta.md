# Phase 49 — Metta host

[ADR 0104](../adr/0104-metta-host.md) · [Port checklist](../future-plan.md#vesper-surfaces-input-and-composition)

## 49.1 External program

Use a sibling Vesper checkout, its nightly Rust toolchain, Alruna, rust-objcopy
and QEMU AArch64. Keep the target application in a separate Cargo workspace
so desktop builds need no Vesper checkout.

1. Discover the program's hard-float metadata during compilation and image assembly.
2. Build the program with Vesper's runtime, allocator, logging and Meddle imports.
3. Bundle it alongside the normal services and boot the image on an emulated Pi 3.
4. Require the guest to allocate and check a vector, execute floating-point
   arithmetic and report the checked result through the log server. Fail on timeout.

## 49.2 Headless counter

1. Convert the counter's dependency chain to `no_std` and `alloc`, including
   the layout and text types exposed by `syna-core`. Keep inspection buildable.
2. Share one replay between the desktop counter and the external Metta guest.
   Compare direct property writes and signal bindings through reparenting,
   inherited style changes, an increment and a repeated write.
3. Check expected labels, sizes and idle passes on both targets. Run the
   focused host suites, target Clippy and `just metta-probe`. Require the
   log server to report the counter result after the startup checks.

## 49.3 Widgets and static catalogs

1. Build the widget dependency graph with `core` and `alloc`. Preserve
   default Fluent and MO support for existing applications.
2. Use generated table entries for plain captions and simple arguments.
   Test context, fallback, locale changes and unsupported syntax.
3. Run a flex counter with real retained controls. Hit a measured button
   with synthetic pointer events and activate a second control by keyboard.
   Check the resulting label, semantics, focus and idle behavior on desktop
   and under `just metta-probe`. Run both localization configurations.

## 49.4 Bundled fonts and shaping

1. Map DejaVu Sans and Noto Sans Tamil through Kickstart resources. Feed
   the same files to the desktop replay in the same fallback order.
2. Exercise combining marks, bidirectional runs, Tamil fallback, missing
   glyphs and width-dependent reflow. Check reuse of the shaped layout.
3. Install the engine on the widget counter and verify the actual label
   paragraphs. Compare line ranges, ink, glyphs and positioning with the
   desktop reference on every QEMU run. Record memory changes separately
   from the CPU pixel comparison in 49.5.

## 49.5 Offscreen CPU rendering

1. Build extraction, retained scenes and Vello CPU with `alloc` and portable
   math on Vesper. Keep the desktop render worker behind a default feature.
2. Extract the shaped, localized widget replay. Apply incremental transactions
   to an independent scene, check damage and skip rasterization while idle.
3. Compare premultiplied RGBA output for the initial and incremented counter
   with the desktop reference in `just metta-probe`. Verify glyph ink,
   changed pixels and the memory grant. Keep compositor mapping for 49.6.

## 49.6 Compositor presentation

1. Use Vesper's compositor client and surface helpers in the external guest.
   Check the frame count and map the lent Frames before writing any pixels.
2. Present the 49.5 replay through the actual window. Check pitch, channel
   order, premultiplied alpha, first paint and bounded updates. Preserve
   headless checks and leave the last frame visible until QEMU closes.
3. Run `just metta-probe` and inspect the emulated display. Provide
   `just metta-run` for the graphical session.

## 49.7 Live input and wakeups

1. Post compositor receive buffers before window creation. Sleep on the
   channel, batch window-local HID records through Sync and resynchronize
   focus, modifiers and pointer state from a snapshot on loss.
2. Keep the replay's UI and scene alive. Route input through Syna and
   commit only changed pixels.
3. Exercise keyboard and pointer via USB in `just metta-probe`, and
   support selected physical USB devices in `just metta-run`.

## 49.8 Damage, animation and idle behavior

1. Clip scene damage to the surface, round outward and bound each commit.
   Keep the full-frame replay as an independent pixel oracle.
2. Enable themed button motion after replay. Wait for compositor input or
   the next UI deadline and return to indefinite waiting after settling.
3. Reconstruct animated frames in desktop tests. Run `just metta-probe`
   to verify USB input, timed samples, partial commits and idle scanout.

## 49.9 Multi-client isolation and teardown

1. Launch two independent Vesper programs with separate compositor badges.
   Place a direct-drawing peer beside the Syna counter and verify that
   commit and destroy reject another client's window.
2. Check rejected placement resize, keyboard focus transfer, independent
   redraw and stable idle output. Destroy the peer window, release local
   Frame mappings, reject stale calls and recreate at the same address.
3. Drive both programs with USB in `just metta-probe`. Compare scanout
   before and after each transfer and repeat with a fresh boot. Keep
   `just metta-run` interactive.

## Remaining milestones

49.10 measures on hardware.

## 49.1 reproduction and result

Run `just metta-probe` from Syna with the two checkouts named `syna` and
`vesper` in the same directory. Use the matching Alruna changes in Vesper.
The `local` source in [sources.compdl](../../metta/sources.compdl) leaves
the developer checkout in place. Alruna patches the guest's dependencies to
Vesper, builds the external package with the user-fp profile and locates its
hard-float binary when building Kickstart. The probe image includes
`images/vesper.compdl` without modifying the normal boot list.

On 2026-12-28 the emulated Pi 3 logged
`I syna-probe: syna-probe PASS samples=1024 sum=262400`. The probe mapped
one 2 MiB heap Frame from a 4 MiB memory grant. The ELF contained an AArch64
`fadd` and measured 35,711 bytes of text, 152 of data and 2,657 of BSS
with `rust-size`. Inspect `vesper/target/syna-qemu/boot.log` after the run.
This verifies external startup and services only. No toolkit code or physical
board was exercised.

## 49.2 results

On 2026-12-28 `cargo run -p counter` and `just metta-probe` ran the same
[replay](../../../examples/counter/src/lib.rs). Both checked all seven pass
counts per frame, direct versus bound output and inherited sizes (18 → 16).
QEMU reported `counter PASS frames=3 final=Count: 1 idle=[0, 0, 0, 0, 0, 0, 0]`.
The guest retained the 2 MiB heap and 4 MiB memory grant.

The five converted crates are `syna-reactive`, `syna-world`, `syna-layout`,
`syna-text` and `syna-core`. Hash tables use hashbrown. Layout uses libm and
the font dependencies build without the standard library. The counter uses
fallback label measurements. Shaping with actual fonts is still a 49.4 check.

The release probe ELF has 1,097,676 bytes of code and 3,367,950 bytes of
read-only data (`rust-size -A`). The linked layout path includes Parley and
Harfrust even with no font engine installed. Recheck this baseline with
bundled fonts. These section sizes exclude debug information and do not
measure live heap consumption.

## 49.3 results

On 2026-12-28 `just metta-probe` reported
`widgets PASS locale=es pointer=1 keyboard=0 idle`. The [shared replay](../../../examples/counter/src/widgets.rs)
switches a flex column from English to Spanish, clicks Sumar at its measured
center, uses Tab and Enter to activate Reiniciar and checks an idle frame.
These are synthetic events routed through Syna. The guest has no window yet.

Run `cargo test -p counter --features widgets` for the static path. Add
`-p syna-widgets -p syna-l10n` to enable their default Fluent evaluator.
For portable controls disable the default features of both dependencies
and enable `syna-l10n/static-messages`. The same `tr!` macro and inherited
catalog handle plain values and named substitutions. Multiline patterns,
selectors and references require Fluent. Table lookup alone remains
available without an allocator or evaluator.

The QEMU guest kept the 2 MiB heap. The release ELF contained 1,383,168
bytes of code and 3,388,688 bytes of read-only data, up 306,230 bytes
combined from 49.2. This includes the widget replay and its assertions.

## 49.4 results

On 2026-12-28 `just metta-probe` matched the desktop and emulated Pi 3
signatures (`46d6b71cce54f9c1`). The runner computes a fresh reference with
`cargo run -p counter --features widgets --example counter-shaping`.
The [shared replay](../../../examples/counter/src/shaping.rs) includes exact
float bits for layout metrics, glyph positions and ink, plus logical ranges,
visual run order, direction, font indices, glyph IDs and missing counts.
It also runs the localized counter with the font engine installed.

Kickstart maps the two fonts and their licenses read-only. The probe uses
all four resource slots. The fonts total 1,097,744 bytes. Converting their
slices to the current `Arc<[u8]>` font API copies those bytes into the heap.
Keep this cost in mind when sizing raster buffers.

The first run overflowed the startup stack in `Text::styled_in`. The probe
now maps one 2 MiB Frame for its application stack, leaving unmapped space
below it, and one for the heap. This consumes the full 4 MiB RAM grant.
These are reservations, not measured high-water marks. The release ELF had
1,411,100 bytes of code and 3,390,238 bytes of read-only data. The complete
QEMU image was 7,366,984 bytes, including resources.

## 49.5 results

On 2026-12-28 `just metta-probe` matched both desktop checksums on an
emulated Pi 3. Shaping remained `46d6b71cce54f9c1`. The pixel checksum
was `65484245bee26ca1`. Reproduce the desktop reference with
`cargo run -p counter --features render --example counter-shaping`.

The [replay](../../../examples/counter/src/render.rs) applies transactions
to a second scene and folds every premultiplied RGBA pixel in six 320 × 128
frames into one checksum. It covers English, Spanish, button press,
increment, focus transfer and reset. It checks heading ink, verifies that
each changed pixel intersects damage and requires no transaction on idle.
Each non-idle frame is rasterized in full. The compositor remains untested.

The guest disables default features on extraction, scene and render.
Vello CPU uses `libm`, text and the u8 pipeline. Desktop defaults retain the
threaded worker and synchronized presentation state.

Vesper requires a power-of-two RAM grant. Of 8 MiB granted, the probe maps
2 MiB for the stack and 4 MiB for the heap, leaving one Frame unused.
Each pixel buffer occupies 163,840 bytes. Peak usage remains unmeasured.
The guest ELF contains 2,026,084 bytes of code and 3,469,488 bytes of
read-only data. The QEMU image is 8,063,304 bytes, up 696,320 bytes
from 49.4. This includes the replay and its assertions.

## 49.6 results

Run `just metta-run` from the Syna checkout with the 49.1 prerequisites
and a graphical QEMU backend. Close QEMU to exit. The scripted replay runs
quickly and leaves the Spanish counter at zero with Reset focused. Live
keyboard and pointer input belong to 49.7.

Use `just metta-probe` for the same boot and checks without a window on
the host. Both recipes compare the six-frame checksum and use QEMU's
monitor to locate the final desktop reference in the actual scanout.
Inspect `boot.log`, `counter.ppm` and `screen.ppm` under
`../vesper/target/syna-qemu/`. Run one recipe at a time as they share outputs.

On 2026-12-28 the Pi 3 emulator displayed the 320 × 128 window at (24, 24)
on a 1024 × 768 Xbgr8888 display. All 40,960 pixels matched. The guest
mapped one compositor-owned 2 MiB Frame and used a 1,280-byte row pitch.
The boot image grew by 16,384 bytes to 8,079,688 bytes.

The [guest adapter](../../../metta/probe/src/window.rs) composites the
premultiplied counter over white. It commits the full surface once and
then copies and commits the bounding box of differing pixels. Computing
this box reuses the 49.5 verification scan. Measure scene-driven damage
in 49.8 before scaling to larger surfaces. The mapping lives for the
guest lifetime. Hardware, multiple Frames and failure paths remain untested.

## 49.7 results

Run `just metta-run` for the live counter. Click **Sumar** to increment
or **Reiniciar** to reset. Tab and Shift-Tab move focus. Space and Enter
activate the focused button. The initial scripted replay leaves focus
on **Reiniciar**. QEMU forwards host window input to an emulated USB
keyboard and relative mouse behind a hub.

For physical passthrough, specify a spare USB boot keyboard or mouse by
its four-digit hexadecimal vendor and product IDs. For example, if they
match Vesper's test devices, use
`just metta-run --keyboard 04d9:0006 --mouse 093a:2510`. Either argument
can be omitted to emulate that device. QEMU needs access to the selected
device and may take it away from the host until exit. The runner checks
the IDs Vesper actually enumerates. Physical passthrough remains unverified
because QEMU found no USB keyboard or mouse on this host.

On 2026-12-28 `just metta-probe` verified both emulated HID devices through
Vesper's DWC2 driver, USB stack and compositor. The probe checked the
guest's activation log and display pixels after clicking Add, pressing
Space, then Tab and Enter. The counter went from 0 to 1 to 2 and back to 0.
The interactive run leaves control to the user after the initial replay.

The [input adapter](../../../metta/probe/src/input.rs) posts buffers before
window creation, sleeps on the channel and dispatches a batch at each
window Sync. On Dropped it cancels pending presses and restores focus,
modifiers and pointer position from a snapshot. Held controls do not
generate fresh presses. Desktop tests cover stale releases after focus
loss. Forced channel overflow in Vesper remains to be tested.

## 49.8 results

The deterministic six-frame replay keeps reduced motion enabled. The live
counter then enables the theme's button transitions. The guest waits on
the input channel until Syna's next deadline, sampling against Vesper's
monotonic clock. It reads the event count before checking the queue to
avoid losing an arrival between the queue check and sleep. Without a
deadline it blocks on the channel indefinitely.

The CPU backend rounds damage outward and clips each rectangle before
taking their union. The first commit covers the whole surface. Subsequent
commits copy only the affected bounds. Live operation drops the previous
163,840-byte RGBA buffer and the full pixel comparison. Vello CPU still
rasterizes a full frame for visible damage.

Run `cargo +nightly test -p counter -p syna-render --features counter/render`
to verify fractional clipping, redraw reconstruction, button retargeting
and early or idle wakes. The animated replay releases the pointer between
deadlines and compares each reconstructed surface to the full raster.

On 2026-12-28 `just metta-probe` exercised a USB click, a 35 ms Space
press during the 80 ms press transition, Tab and Enter. The counter
followed 0 → 1 → 2 → 0. Across 65 timer samples and 67 live commits the
client copied 527,088 of 2,744,320 possible pixels (19.2%). These counts
depend on emulator scheduling. Both the scanout and idle report count
stayed stable across a 250 ms quiet interval after settling. This checks
client behavior in QEMU. It does not measure physical refresh rate,
power use or compositor presentation latency.

## 49.9 results

Run `just metta-run` to open the counter and a second client that draws a
palette directly into its own mapped surface. Click the palette to focus
it. Space or Enter moves the white underline. Escape closes and recreates
the palette once, farther right. Click **Sumar** to return to the counter.

The [probe image](../../../metta/image.compdl) starts the same executable
twice as independent programs. Each has its own address space, event
channel, compositor badge and 8 MiB RAM grant. The peer has no font
resources. Title lookup identifies the other program's live window.
Placement is a separate authority and can address either window.

`just metta-probe` checks both directions of foreign commit and destroy
(`NoWindow`), rejected resize (`NotImplemented`), focus transfer, keyboard
routing and independent redraw. The peer destroys its window, unmaps the
Frames using the keys that created the mappings and deletes the local
keys. Stale commit, destroy and resize must return `NoWindow`. The new
window uses the same virtual address and the existing input channel.

This exercises window recreation in a running process. Vesper retains
compositor surface allocations and slots after destroy, so the demo
limits recreation to one per boot. Process restart with another client
still running and repeated surface reclamation remain future checks.

On 2026-12-28 two fresh Pi 3 QEMU boots passed the two-client checks.
The palette moved from window 1 to 3, with the old location cleared
and the counter unchanged during palette redraw and recreation. USB
input then advanced the original counter from 0 to 1 to 2. The image
measured 13,637,960 bytes with both programs. Inspect `palette.ppm` and
`boot.log` in `../vesper/target/syna-qemu/` after the headless test.
