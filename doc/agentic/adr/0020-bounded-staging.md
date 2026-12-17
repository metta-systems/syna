# ADR 0020 — Bounded atomic render staging

Accepted on 2026-12-17 for [phase 13](../plan/13-render-recovery.md). Extends [ADR 0010](0010-render-isolation.md).

## Decision

The user chose atomic staging with a sender that knows the queue limit. The [20,000-panel reproduction](../research-coverage.md) exceeded the host's 2 MiB queue even after all credits returned. A hard queue-size cutoff would prevent recovery after small deltas built a larger scene. A larger single-message allowance would bypass the queue bound.

Use the worker's configured byte limit for each chunk. Account for the transaction header, operation storage and payloads. Split fonts on bytes and glyph runs on whole glyphs. Drain older work and allow one staged journal with one chunk in flight. Each intermediate credit wakes the producer. Apply and acknowledge the epoch once, after assembly and validation.

## Consequences

The implementation defaults to a logical staging cap of 32 MiB or the queue budget if larger. Configure it with `Worker::with_staging_limit`. This is a host default, independent of target memory policy. Both sender and receiver need space during transfer. Scene storage, temporary payload copies, allocator overhead and render resources are separate.

Only congestion is retryable. Report insufficient chunk capacity or an excessive journal immediately. A rejected recovery snapshot is terminal for the example. Keep the last published scene intact until validation succeeds. Preserve ordered commands until successful application and keep retirement independent of transfer credits.
