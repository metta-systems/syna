# ADR 0068 — Host resource budgets

Accepted 2026-12-20 for [phase 35](../plan/35-resource-optimization.md). Decisions 1B, 2A and 3A.

Measure individual stripped release executables with their embedded assets and peak process RSS for the named workloads. Keep the more aggressive package targets and moderate memory targets. Track macOS footprint separately.

| Workload | Stripped size | Peak RSS |
|---|---:|---:|
| Desktop counter | 10 MiB | 128 MiB |
| Full generated Markdown reader | 15 MiB | 128 MiB |
| 100,000-block CPU replay | — | 512 MiB |

The alternative package ceilings of 16 and 21 MiB would permit the current binaries. The tighter 64, 96 and 256 MiB memory limits remain potential future targets. The portable counter is a control for the cost of the desktop stack.

Profile allocations before changing storage. Prioritize editing, resizing and resource lifetime before package size. Preserve behavior and accessibility. Rerun the same workloads and report 8.33 ms CPU deadline misses independently of GPU completion and actual presentation.
