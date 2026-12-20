# Phase 13 — Render recovery

Completed under [ADR 0020](../adr/0020-bounded-staging.md). See the [host plan](../implementation-plan.md).

## Implementation

1. [Measure operations](../../../crates/syna-scene/src/lib.rs) with the same accounting used for transactions. Use the actual worker budget to [split and reassemble](../../../crates/syna-render/src/staging.rs) deltas and snapshots.
2. [Poll the worker](../../../crates/syna-render/src/lib.rs) on every wakeup. A staged credit schedules the next chunk. Only a successful applied event acknowledges ordered commands. A retirement event still controls visual reuse.
3. [Recover on the host](../../../examples/counter-window/src/main.rs) with the latest snapshot after congestion or a rejected delta. Stop on permanent failure and report the limit or validation error.

## Verification

- `cargo test -p syna-render` covers the 20,000-panel snapshot, exact and uneven byte limits, invalid resources, partial shutdown, invalid final operations, credit accounting and command overflow.
- `cargo test -p counter-window stalled_worker` transfers real font data through a 16 KiB queue. The stalled renderer rejects a stale delta. Recovery matches the current UI scene and delivers pending commands in order exactly once.
- `cargo test -p syna-extract credit_during_stall` verifies that application credits cannot prematurely recycle a visual ID.

The 2 MiB host queue carries the 2,240,048-byte snapshot in two chunks on the tested host. Queue and staging counters return to zero. Tests check logical byte bounds. [Phase 35.4](35-resource-optimization.md#recovery-and-image-lifetime) measured peak process memory and recovery latency after a rejected delta.
