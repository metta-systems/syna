# Deterministic Syna replays

Run `just -f Justfile.testing headless` from the workspace root to verify the [counter](../../examples/counter-window/counter.kdl), [chat](../../examples/list-window/chat.kdl), [chat menu](../../examples/list-window/keyboard.kdl) and [Markdown reader](../../examples/markdown-common/keyboard.kdl). For a single script, run

```sh
cargo run --release --locked -p counter-window --features headless -- \
    --headless examples/counter-window/counter.kdl target/headless
```

## Portable applications

Run `just host-headless` for the [shared client](../../examples/host/src/lib.rs). This recipe rejects native window, GPU, AccessKit and system clipboard dependencies. It runs with the default desktop feature disabled. Use `Hosted::new(app)` to adapt an implementation of `syna::host::Application` to the script runner. Each frame pumps one bounded batch of messages with virtual time and a private memory clipboard.

## Rust integration

Enable the `headless` feature of `syna`. Implement `HeadlessApp` using your normal input handlers and frame update. Override `semantics` for custom providers. Create a fresh app each time with fixed data and a private `MemoryClipboard`. For a replay-only binary, call `cli(factory)`. It uses `argh` to handle `--headless SCRIPT OUTPUT`, help and usage errors. In a multi-mode application, parse the arguments once and call `run_script(factory, &script, &output)` before opening a window.

```rust
use syna::headless::{HeadlessApp, Step, verify};

fn check<A: HeadlessApp>(create: impl FnMut() -> A) -> Result<(), String> {
    let steps = [
        Step::Viewport { size: syna::core::Size { width: 640., height: 360. }, scale: 1. },
        Step::Tap([210., 225.]),
        Step::ExpectText("Count: 1".into()),
    ];
    verify(create, &steps, None)
}
```

`verify` compares two fresh instances after each step. Failures report the step, simulated time and first differing tree field or pixel. Supply an output directory to write requested artifacts. For single-instance checks use `Runner::step` and `Runner::capture`.

## KDL commands

- Start with `viewport 640 360 scale=1.5`. Dimensions and taps use logical units. Scale defaults to 1. Each physical side is limited to 16,384 pixels and the image to 16,777,216 pixels.
- Use `advance 100` for 100 simulated milliseconds. `expect-idle` checks one frame at the current time. Looping animations fail this check immediately.
- Send `tap 210 225`, `scroll 500`, `magnify 210 225 1.25` (logical x, y and positive relative zoom factor), `key Enter` or `text "Hello"`. Adapters decide which inputs they support.
- Use `focus`, `click`, `context-menu` and `expect-focus` with an exact label or value, or a one-based list position. The target must be unique and mounted. `expect-text "Count: 1"` matches any exact semantic label or value.
- Use `screenshot "frame.png"`, `dump-world "world.json"` and `dump-accessibility "tree.json"` with plain filenames. Repeated names overwrite earlier files. Treat artifacts as sensitive because pixels and semantic values can contain user text.

## Pointer replay

Run the [ink example](../../examples/pen-demo/ink.kdl) without a native window.

```sh
cargo run -p pen-demo --no-default-features --features headless -- \
    --headless examples/pen-demo/ink.kdl target/ink-replay
```

A pointer command takes a device, unsigned ID, phase and logical x and y.
Use a distinct ID for each simultaneous pointer. Devices are `mouse`,
`touch` and `pen`. Phases are `down`, `move`, `up` and `cancel`.
Down and up use the primary button.

```kdl
viewport 640 400
pointer pen 7 down 40 125 pressure=0.1
pointer pen 7 move {
    sample 2 50 130 pressure=0.4 tilt-x=10 tilt-y=-15
    sample 4 50 130 pressure=0.8 width=2.5 height=3
}
pointer pen 7 up 50 130
```

Each sample offset is in milliseconds from the start of the move step.
Offsets must be nondecreasing. All samples reach the app in order, even
at identical positions. The runner advances to the last offset and draws
one frame. Omitted measurements are absent on that sample.

Touch and pen accept `pressure` (0–1) and paired `width` and `height`
(nonnegative logical units). Pen also accepts paired `tilt-x` and `tilt-y`
(−90° to 90°), `twist` (0° to below 360°), `tangential-pressure` (−1 to 1),
`distance` (millimetres) and `tool` (pen, brush, airbrush, eraser or other).
