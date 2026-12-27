# 0113 — Compile protocol adapters into Uvvy

Accepted 2026-12-27 · [Phase 48](../plan/48-uvvy.md) · [D5](../plan/48-uvvy-decisions.md)

Use compiled-in Rust adapters with private, protocol-independent contracts
for events, commands and capabilities. A separately deployed plugin
protocol would add versioning and process management before the contracts
have been tested with two real services.

Keep SDK types inside each adapter. View models combine projections from
multiple accounts. Verify shared components against fixtures and both live
adapters. SDK replacement must leave the same component contracts usable.
