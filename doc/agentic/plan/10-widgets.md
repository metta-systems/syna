# Phase 10 — Reusable widgets

[Roadmap](README.md) · [Input dispatch](09-input-dispatch.md) · [Bindings](../adr/0009-reactive-bindings.md)

**Goal** — Build the counter from a label, buttons and a container through the public UI API.

## Implementation steps

1. Define how widgets create and update retained entities. Start with the existing label and a simple column using current layout behaviour. Preserve entity identity across value changes.
2. Add a button with content, an accessible name, a focus target and a single activation action. Specify transitions for hover, press, release, cancellation, keyboard activation and disabled state.
3. Resolve normal, focused, hovered, pressed and disabled styles through typed properties. Expose semantic role, name, state and available actions alongside visual output.
4. Compose an app with an increment button, a reset button and a bound count label. Disable reset at zero. Keep application state in signals and host-specific operations in the window driver.
5. Remove a widget subtree and verify that its bindings, input state and visuals are released through their existing owners.

## Acceptance and measurements

- [x] Pointer and keyboard activation each produce one action. Dragging out and releasing, cancellation and disabled controls produce none.
- [x] Inspect focus indication and semantic state before and after reset. Changing the count preserves focus and unrelated widget identity.
- [x] Run the example through both renderers. Record changed entities, passes and visual operations per interaction. The app creates no scene transactions itself.

## Results

Completed 2026-12-17 under [ADR 0015](../adr/0015-widgets.md). The [counter](../../../examples/counter-window/src/widgets.rs) uses [syna-widgets](../../../crates/syna-widgets/src/lib.rs) with four fixed rows. A single signal drives the count label and Reset eligibility. Reset loses focus when it becomes disabled. The two-pixel mint border stays visible across hover and press.

Run `cargo run -p counter-window` to try the controls. Click Increment, press Space, then Tab and Enter to reset. Append one of the following options after `--` to replay the trace.

- `--cpu` prints the [per-event measurements](10-widget-host.csv) using vello_cpu.
- `--offscreen` checks the CPU and GPU fills and focus borders exactly. Independent Metal rasterizations of glyph edges differed by up to one level per channel, the tolerance used for retained versus full redraws.
- `--smoke` checks startup presentation, input, resize and restore in the window.
- `--record` saves startup and focused Reset frames to `target/widgets-0.png` and `target/widgets-15.png` alongside the earlier reference frames.

The trace counts unique entities marked for extraction, visits to each scheduler pass and visual creates, updates and removals. A repeated Space press and a disabled Reset click emitted no visual operations. Releasing Space to increment from one to two updated two visuals. Resetting to zero updated four.

The widget layer scans buttons and refreshes input geometry on each update. It resolves interaction state after layout so moving a button beneath a stationary pointer updates hover in the same frame. The second scheduler run applies paint changes before extraction. Accessibility data stays in the UI world until a platform adapter is added.
