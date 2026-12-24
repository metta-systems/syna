# Syna implementation steps

Follow the [active implementation plan](../implementation-plan.md). Before
starting a phase, write focused steps in this directory with prerequisites,
acceptance checks and reproduction commands. Keep only outstanding work in
the active plan. Record measurements in the relevant phase file.

## Decisions

Each phase lists open questions. Capture the user's choices in [ADR records](../adr/README.md) and link the relevant record from the phase. Treat module names, examples and benchmark candidates as proposals.

## Validation across phases

- Keep reproducible mutation traces with seeds, expected state and the first divergent operation. Extend the reference model each phase. Recompute from authoritative inputs without consulting incremental caches.
- Use `-p <package>` for focused Cargo checks. Validate the workspace with `just build`, `just test` and `just clippy`. Run `just l10n` after changing localization messages or translations.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Start on the host. Repeat target-specific checks on Metta hardware.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add phase-specific measurements as the relevant code becomes available. Keep simulated and target results separate.
