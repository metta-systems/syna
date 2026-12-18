# Phase 25 — Declarative animations

[Roadmap](../implementation-plan.md#25-declarative-animations) · [UI-driven transitions](../adr/0018-animation.md) · [Input dispatch](../adr/0014-input-dispatch.md) · [Animation ownership research](../../research/04-hierarchical-reactive-ecs.md#animation-ownership)

## Starting point

[Animation](../../../crates/syna-animation/src/lib.rs) already provides typed interpolation, delayed transitions, linear and cubic-out easing, retargeting and a shared frame deadline. [Widgets](../../../crates/syna-widgets/src/motion.rs) store motion with its owner. The [Markdown reader](../../../examples/markdown-window/src/reader.rs) passes zero time to each update. Its [host](../../../examples/markdown-window/src/main.rs) schedules presentation retries only.

## Accepted decisions

[ADR 0032](../adr/0032-declarative-motion.md) records typed composition with property helpers, true reversal and independent visual sampling with presentation feedback.

## Implementation steps

1. Record the decisions in an ADR. Preserve existing button transitions, label reveals and chat loops as regression fixtures.
2. Compose delayed and eased segments sequentially and in parallel. Use a single monotonic timestamp. Specify how shorter tracks hold their endpoints and how a late frame skips completed segments. Test zero duration, exact boundaries and long stalls with a manual clock.
3. Test interruption during delays and active segments. Cancellation returns the sampled value and removes pending wakeups. Removing the owner must leave no writes to a recycled entity. Reduced motion settles immediately, including mid-animation.
4. Animate the active outline entry and View/Edit control. Keep focus immediate and document layout stable. Verify pointer and accessibility bounds during reversal, resizing and outline recycling. Preserve selection and IME state.
5. Pass elapsed time through the reader. Schedule visual deadlines in the worker independently of UI retries, stop waking at rest and handle occlusion. Exercise the same path with deterministic replay timestamps.
6. Follow [workspace validation](README.md#validation-across-phases). Compare retained and full CPU and Metal frames at 1× and 1.5×. Measure idle and active tracks at 1k, 10k and 100k owners, including sparse activity. Report UI and rendering p99 against 8.33 ms and test native presentation separately.

## Host walkthrough

Run `cargo run --release -p markdown-window`. Use a window at least 740 logical pixels wide. Scroll between headings to move and recolor the active entry. Press F2 twice quickly to reverse the Edit/View control. Repeat with `-- --reduced-motion` to settle immediately. This flag is a host preference.

The UI supplies target properties. For example, attach a declaration once and then change the offset through a literal or binding.

```rust
use syna::{animation::Timing, prelude::*};

ui.world.insert(entity, Transitions(Animate {
    offset: Some(Timing::millis(240)),
    ..Default::default()
})).unwrap();
ui.world.set(entity, PaintStyle::OFFSET, [0., -9.]).unwrap();
```

Use `Extractor::extract_at` with `worker.elapsed()` and the reduced-motion preference. The first extraction installs the target. Subsequent changes start transitions. `extract` remains immediate. Group opacity requires a group anchor on the original visual. Color changes interpolate straight RGBA. Animated transforms currently cover translation.

Build a sequence with `Track::new(now, start).then(first, timing).then(last, timing)`. Call `frame.play(&track)` for each parallel track. A completed track holds its endpoint. Retargeting to the previous endpoint during playback reverses the playhead. A new endpoint starts from the current sample. Use `cancel(now)` to hold that sample. To freeze a submitted visual, commit the sampled value as the new model target without a transition. `StopMotion` alone settles at the existing target.

## Recovery and input

Snapshots carry track origins in the worker's clock domain. The producer owns the model. The worker samples frozen scenes between transactions and damages the previous and current positions. Timer draws consume no UI credits or additional epochs. A timeline is one indivisible operation charged to the queue. An insufficient byte budget reports the required minimum. Removing the visual discards its tracks.

The reader watches generation-qualified rectangular controls. Successful present requests update their clipped screen bounds for pointer targeting and AccessKit. Geometry notifications coalesce while the UI is busy. This covers translated rectangles in the reader. Precise display-time input reconciliation, arbitrary moving clip paths and system window motion require further work. Existing UI-driven widgets continue using committed geometry.

## Results

Apple M3, macOS arm64, release build on parent `1b3ad8e5` with phase 25 changes. The worker test advanced a 160 ms track through a 210 ms UI stall, returned a single application credit and stopped. Reversal, cancellation, reduced motion, rejection, snapshot recovery, owner recycling, occlusion and queue limits have focused tests. Both native `--smoke` runs presented before input and resized successfully, with and without reduced motion.

`--replay` compares CPU output with restored snapshots. `--gpu-replay` checks retained Metal rendering against full redraws within one channel level. Each motion pass uses 120 measured samples and reverses every 15 frames. Values below are p99 milliseconds including sampling, damage and drawing, excluding native presentation.

| Viewport | CPU motion | Metal motion | CPU scroll | Metal scroll |
| --- | ---: | ---: | ---: | ---: |
| 1000 × 760 at 1× | 2.316 | 2.753 | 2.684 | 3.619 |
| 480 × 600 at 1.5× | 1.857 | 3.617 | 1.948 | 5.235 |

Wide Metal scrolling initially took 10.47 ms p99. Applying inactive outline alpha to the glyph color avoided an isolated opacity layer per heading. The counter motion trace returned to idle. Chat scrolling and typing with 100k messages stayed below 0.26 ms p99 on both fixtures.

`--gpu-stall` blocks the producer for 320 ms six times and timestamps offscreen Metal completions. Aligning deadlines to the shared 120 Hz clock improved the median interval from 9.61 to 8.45 ms. The final 176 intervals had p95 9.96 ms and p99 10.56 ms. None exceeded 12 ms. Independent motion continues through stalls, but pacing still misses the 8.33 ms target. Actual display timestamps were unavailable.

`cargo bench -p syna-animation --bench tracks` measures 100 iterations over the active subset of two-segment scalar tracks. At 1k, 10k and 100k owners, fully active p99 was 0.024, 0.201 and 2.002 ms. With 1% active it was 0.33, 2.21 and 21.83 µs. An empty subset took 42 ns. Reserving only the first two segments as needed reduced storage from 272 to 176 bytes per track, excluding allocator overhead. These timings isolate interpolation. Active scene sampling still copies visuals and compares flattened scenes, so the results do not establish 100k-visual rendering throughput.
