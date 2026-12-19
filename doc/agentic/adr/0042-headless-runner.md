# 0042 — Shared headless runner

Accepted 2026-12-18 · [Phase 29](../plan/29-headless-runner.md)

[0062](0062-host-services.md) supersedes the package name and preserves the umbrella export.

## Context

The counter and chat have different shortcut policies, accessibility providers and performance replays. Both need deterministic input, inspection and CPU output for functional testing.

## Decision

1. **1A** — Package the runner in `syna-headless`. Re-export it as `syna::headless` behind the optional `headless` feature. Keep [inspection](0033-inspection.md) read-only.
2. **2A** — Offer typed Rust steps and a file-driven CLI. Both use the same execution and comparison logic. KDL encodes test steps independently of [declarative UI syntax](0041-native-expressions.md).
3. **3A** — Applications implement `HeadlessApp` to dispatch input, produce a frame at a given time and viewport, and expose their [portable semantics](0035-accessibility.md). The runner owns time, the scene, capture and verification.

## Consequences

Application factories must isolate mutable state and fix any random or external inputs. The example binaries retain their native dependencies but skip desktop initialization during replay. Keep specialized benchmarks separate because comparing two full CPU renders per checkpoint changes the workload.
