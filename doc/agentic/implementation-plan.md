# Syna implementation plan

Follow [ADR 0102](adr/0102-roadmap-order.md) in approximate priority order.
Before starting each phase, agree on unresolved interfaces and write
[focused steps](plan/README.md). Carry platform gaps found in Uvvy into
the relevant host phase with a reproducible example.

## 46. General SVG image support

Implement the [vector image path](adr/0095-svg.md) behind an optional feature.
Parse self-contained SVG into reusable paint geometry. Support fills, strokes,
gradients, transforms, clips, intrinsic sizing and viewBox fitting. Bound input
complexity and diagnose unsupported content. Keep the button icon cache separate.

**Check** Compare CPU and GPU output with references at fractional zoom and
multiple display scales. Verify clipping, damage after edits, geometry reuse
and the frame and binary size costs of enabling SVG.

## 47. App Center completion and Linux backend

Finish the [remaining routes](plan/37-flutter-catalog.md#372-results-and-limits)
and match Ubuntu layouts, imagery, fonts and installed Yaru resources.
Connect package operations to Linux services through providers. Retain mock
overrides for deterministic tests.

**Check** Compare compact and wide screens on Ubuntu. Exercise search, details,
install, update, removal, cancellation and failure recovery in a disposable
environment. Verify keyboard and screen-reader navigation across routes.

## 48. Cross-platform Uvvy application

Agree on the service contract, first user task and client repository. Build
the workflow on desktop with fixtures, then connect the real service. Share
application state across macOS, Linux, Windows, iOS, Android and web. Keep
reusable controls in Syna and service policy in Uvvy.

**Check** Package and run the task on all three desktops. Replay success,
failure and retry headlessly. Exercise the same workflow on mobile and web,
record blockers and repeat affected checks in phases 52 and 53.

## 49. Metta and Vesper integration

Follow the [target checklist](future-plan.md#vesper-surfaces-input-and-composition).
Link a counter on the target and resolve portability issues in allocation,
text shaping and software rendering. Compare offscreen output with a desktop
reference before mapping compositor Frames and committing damaged pixels.
Route input through Syna and recover dropped events from a snapshot.

**Check** Operate the counter on Metta alongside a second client. Verify
focus transfer, idle behavior, rejected resize, teardown and relaunch.
Measure copies, memory and input-to-commit latency. Test surface replacement
when supported. Keep GPU and embedding work outside the first target test.

## 50. Desktop verification and hot reload

### Native editing and accessibility

Exercise Uvvy, chat and Markdown on macOS, Linux and Windows. Test clipboard
round trips, real IME composition, candidate placement, focus recovery and
live screen-reader switching. Verify recycled list totals, menu states,
selection and spoken table coordinates with VoiceOver, Orca and a Windows
screen reader.

### Cross-platform hot reload

Exercise [Rust patching and restart](plan/34.2-rust-patches.md) on all three
desktops. Test invalid edits, checkpoint restoration and repeated reloads.

**Check** Record native results per host and input method. Verify preserved
state, recovery after failed builds and memory growth over long reload sessions.

## 51. Desktop performance and shipping profile

Measure Linux Vulkan and Windows DX12 and Vulkan separately on verified
120 Hz displays. Reproduce [outstanding workloads](plan/35-resource-optimization.md)
for large edits, accessible mode switches, dense resize and inherited updates.
Compare release profiles using Uvvy and the reference demos.

**Check** Report sustained frame misses against 8.33 ms, p50/p95/p99 latency,
startup, peak and retained memory, binary size and power where measurable.
Separate CPU work, GPU completion and presentation. Select a shipping profile
against the [resource budgets](adr/0068-resource-budgets.md).

## 52. Mobile hosts and Android GPU rendering

Complete [native mobile services](plan/44-mobile.md) for accessibility,
keyboard input, clipboard, file access and scrolling. Implement Android GPU
presentation with CPU fallback. Compare iOS Metal and CPU on the same device.

**Check** Run Uvvy on physical Android and iOS devices. Verify rotation,
suspend and resume, editing, accessibility, rendering recovery, frame times
and power use.

## 53. Web DOM renderer and browser integration

Implement the [retained DOM backend](plan/40-web.md#406--dom-rendering).
Patch controls by identity and synchronize layout, styles, focus, selection
and semantics. Keep canvas available for custom drawing.

**Check** Run the same A2UI search app through both backends. Verify Uvvy,
real IME and clipboard input, narrow layouts and accessibility roles.
Measure release-build editing and Markdown resize costs across browsers.

## 54. A2UI interoperability and scalability

Close [catalog gaps](plan/39-a2ui.md#results-and-limits) in rich controls,
icons, numeric input, accessibility, formatting and interpolation. Virtualize
large lists and limit invalidation to affected data paths.

**Check** Use a remote producer and schema fixtures. Verify streamed updates,
focus, native editing and spoken output. Measure update cost and memory as
the data set grows.

## 55. PDF and Mermaid fidelity and performance

Compare [PDF](plan/43-pdf.md) rendering on long and image-heavy documents.
Profile extended editing sessions. Compare [Mermaid](plan/pele.md) diagrams
with upstream Pele and address dense layouts, overlapping labels and gradients.

**Check** Retain reference comparisons and reproducible release workloads.
Measure startup, binary size, frame times and memory. Verify native spoken
navigation and document unsupported cases.
