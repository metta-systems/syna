# 0109 — Keep Uvvy in its own repository

Accepted 2026-12-27 · [Phase 48](../plan/48-uvvy.md) · [D1](../plan/48-uvvy-decisions.md)

Use the existing checkout at `~/Projects/uvvy` for the standalone application,
including its adapters, visual descriptions and workflow tests. Keep Syna
framework changes and minimal regressions in this repository. An example in
the Syna workspace would couple the application’s dependency resolution
and release cycle to the framework.

Verify that Uvvy builds independently. Document how to use a local Syna
checkout for joint development and how to reproduce the dependency in CI.
Follow [ADR 0094](0094-crate-dependencies.md) at the application boundary.
