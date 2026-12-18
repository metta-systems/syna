# ADR 0040 — Optimize after the host developer tools

Accepted 2026-12-18 for [phase 35](../implementation-plan.md#35-resource-optimization).

**3A.** Schedule resource optimization after live reload and before optional adapters and ports. Waiting for all importers and platforms would postpone work on [known typing and memory costs](../plan/27-accessibility.md#timings).

Keep measuring changes throughout phases 29–34. Use the headless runner to replay identical workloads in release builds. Measure memory after reload and teardown, package size and frame deadlines. Report actual presentation separately from GPU completion.
