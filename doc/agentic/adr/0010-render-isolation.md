# ADR 0010 — Retained rendering and host backends

Accepted on 2026-12-16 for [phase 6](../plan/06-render-isolation.md).

## Decision

Keep scene types and transactions in `syna-scene`. Keep worker ownership, queue credits, retirement and CPU replay in `syna-render`. Put GPU operations in `syna-wgpu` and window events in `examples/counter-window`. The original counter remains headless.

Use separate 64-bit visual IDs with 32-bit slots and generations. A widget may own several visuals. Only recycle slots after retirement and discard exhausted generations.

Publish validated epoch deltas atomically. On rejection, keep the previous scene and recover with a current snapshot. Limit outstanding transactions to two by default in the host and enforce a configurable byte budget. Return credits on application. Allow one bounded pending transaction. Coalesce only adjacent unobserved writes to the same visual. The producer retains ordered overflow for retry, including animation and resource commands.

Track submissions, presentation requests, GPU completion and simulated compositor release separately. Retain immutable payloads until both completion frontiers pass their last use.

## Text and portability

Use Vello with wgpu and exercise vello_cpu immediately on the host. Both consume font bytes and positioned glyphs from the same scene. This replaces the proposed bitmap atlas. The counter maps simple Latin text to glyphs with fixed advances. General shaping, fallback and bidirectional layout remain open.

The CPU prototype is a candidate for Vesper. [ADR 0001](0001-vesper-graphics-api.md) still leaves native graphics and shim compatibility open. Host tests establish neither Vesper compatibility nor hardware performance.
