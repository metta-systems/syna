# Syna implementation plan

Follow [ADR 0102](adr/0102-roadmap-order.md) in approximate priority order.
Before starting each phase, agree on unresolved interfaces and write
[focused steps](plan/README.md). Carry platform gaps found in Uvvy into
the relevant host phase with a reproducible example.

## 48. Cross-platform Uvvy application

Follow the [execution plan](plan/48-uvvy.md) and [decision register](plan/48-uvvy-decisions.md).
Build Uvvy in `~/Projects/uvvy` with native Syna components and editable
`.syna` descriptors. Combine Telegram and Matrix accounts in one inbox with
visible account identity. Use compiled-in async adapters, consistent search
and shared view models. Measure both SDK stores before adding another index.
Start rich message cards with [48.6.1 — System font fallback and color emoji](plan/48-uvvy.md#4861--system-font-fallback-and-color-emoji).
Verify text shaping and editing in Syna, compare CPU and GPU output,
then repeat the inbox and composer checks in Uvvy.

**Check** Replay with fixtures, then package and run both accounts together
on all three desktops. Verify independent login, delivery and recovery.
Exercise the same workflow on mobile and web, record blockers and repeat
affected checks in phases 52 and 53.

## 49. Metta and Vesper integration

See the [49.10 board measurements](plan/49-metta.md#4910-board-validation)
and [target checklist](future-plan.md#vesper-surfaces-input-and-composition).
Repeat input recovery with dedicated USB devices passed through to QEMU.

**Check** Verify recovery without false activation. Test process relaunch,
surface recycling and resize replacement when supported. Keep GPU and
embedding work outside the first target test.

## 50. Desktop verification and hot reload

### Native editing and accessibility

Follow the [desktop accessibility plan](plan/50-desktop-accessibility.md)
from 50.2 through 50.6. Verify spoken roles and state changes for
checkboxes, radio buttons and tabs on each desktop.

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
Extend the [pen prototype](plan/pen-input.md) to native multi-contact input
and test stylus axes, hover and cancellation on the OnePlus Pad.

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
