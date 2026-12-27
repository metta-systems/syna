- loose ends
- metta integration, software rendering, how to even implement that

* [Phase 48 — Uvvy](doc/agentic/plan/48-uvvy.md) for Linux, Windows, macOS, iOS, Android and web. See the [decision register](doc/agentic/plan/48-uvvy-decisions.md).

--- outstanding work after phase 28

Outstanding work

| Phase         | Remaining gaps                                   |
| ------------- | ------------------------------------------------ |
| 17–19, 21, 23 | Native VoiceOver, clipboard and IME verification |
| 27            | Spoken table navigation and column numbering     |

---

### 120 Hz validation

I've updated the plan to allow three independent routes.

2. Linux on the same PC — Vulkan.
3. Windows — DX12 and Vulkan.

---

## 1. Unfinished implementation

| Phase    | Area            | Remaining work                                                                                                                                     |
| -------- | --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| 35       | Performance     | Large paragraph editing, accessible editor activation, dense layout updates and inherited-property propagation at 100k entities.                   |
| 37       | Flutter adapter | Variable-height virtual sections, automatic viewport sizing and responsive Markdown embedding.                                                     |
| 39       | A2UI            | Rich button children, Markdown content, themed icons, numeric inputs, accessibility roles, formatting, interpolation and incremental invalidation. |
| 40.6     | DOM renderer    | Entirely pending. The existing DOM example is a handwritten comparison fixture. Syna still needs a general DOM rendering backend.                  |
| 43.6     | PDF viewer      | Fidelity and performance evaluation against long and image-heavy documents. Long editing history needs profiling.                                  |
| 44       | Android         | Physical-device support validation, GPU rendering, native accessibility, keyboard and clipboard integration.                                       |
| 44.1     | iOS             | Native text input, accessibility, clipboard, inertial scrolling and file access. Metal rendering works.                                            |
| ADR 0095 | SVG images      | Button icons work. General-purpose, zoomable vector Image content using retained paint primitives is still missing.                                |
| Pele     | Mermaid         | Upstream visual parity, dense diagram layout, connector overlaps, gradients and large-diagram performance.                                         |

Relevant plans — Flutter, A2UI, Web, PDF, Mobile, Pele.

## 2. Implemented but insufficiently verified

| Phase      | Outstanding checks                                                                                      |
| ---------- | ------------------------------------------------------------------------------------------------------- |
| 17–18      | VoiceOver list numbering after recycling, menu announcements and focus restoration.                     |
| 19, 21, 23 | Real IME composition, candidate positioning, clipboard and spoken selection in transformed editors.     |
| 27         | VoiceOver table traversal and correct spoken column numbering.                                          |
| 28         | Weblate round trip, native-speaker translation review and localized screen-reader output.               |
| 30         | Screen-reader activation switching, Linux AT-SPI and Orca.                                              |
| 34.2       | Rust hot patching and restart on Linux and Windows, long-running library memory usage.                  |
| 35.5–35.6  | Linux Vulkan and Windows DX12/Vulkan 120 Hz measurements, input-to-photon timing and power consumption. |
| 37         | Actual installed Ubuntu Yaru resources, fonts and packaging.                                            |
| 40         | Real browser IME, clipboard, display scaling and release-build Markdown resize measurements.            |
| 43         | Native PDF screen-reader experience and installed Yaru icon rendering.                                  |
| 44.1       | CPU versus Metal frame times and power consumption on physical iPhone.                                  |
| 47 | [App Center](doc/agentic/plan/47-app-center.md#phase-47-implementation-closeout) — Verify driver changes on supported hardware and production ratings with a consenting account. Compare physical wheel input, icons, focus outlines and text rendering against Ubuntu main. |

The outstanding native accessibility checks (doc/agentic/implementation-plan.md#native-editing-and-accessibility) have been carried forward for quite a few phases now.

## 3. Performance gaps worth revisiting

From the recorded phase 35 measurements:

| Workload                                           |   Recorded result |   Target |
| -------------------------------------------------- | ----------------: | -------: |
| Large paragraph breaks and undo with accessibility |      39.48 ms p99 |  8.33 ms |
| Accessible mode switching at 100k                  |     50/100 misses | 0 misses |
| Local ECS reparenting at 100k                      |       1.05 ms p99 |       ✅ |
| Fixed-window scrolling                             |    8.33 ms median |       ✅ |
| Adaptive Metal resize growth                       | 500/500 presented |       ✅ |

The shipping Cargo profile also remains undecided. The hybrid profile met the recorded size and memory budgets.

I'd leave the accepted macOS resize and startup behavior alone for now.

## 5. Explicitly deferred or unscheduled

These deserve separate planning rather than being treated as unfinished previous phases.

- Metta/Vesper integration, no_std portability and software rendering.
- Incremental Markdown parsing using your future Rust tree-sitter replacement.
- Advanced PDF content editing and reflow.
- A2UI Video, AudioPlayer, media URLs and Modal.
