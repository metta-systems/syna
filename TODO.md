I reviewed the current implementation against TODO.md, the implementation plan, previous phase reports and the latest pen prototype. There are several genuine loose ends, including some that have fallen out of the active plan.

## 1. Pen, touch and ink

The prototype establishes the basic input model. There is still substantial work before applications can rely on it for handwriting or illustration.

| Area | Status | Remaining work |
|---|---|---|
| Unified pointer events | ✅ | Mouse, touch and pen share routing and capture |
| Pressure and orientation | ✅ | Synthetic verification passed |
| Desktop touchscreen | 🟡 | Winit integration exists, needs Framework testing |
| Native desktop stylus | ❌ | Winit currently exposes touch or mouse without full pen information |
| Browser stylus | 🟡 | Implemented, requires physical device testing |
| Android stylus | ❌ | Native bridge discards additional contacts and pen measurements |
| iOS Pencil | ❌ | Native bridge forwards one contact and coordinates |
| Palm rejection | ❌ | No policy or gesture arbitration |
| Coalesced samples | ❌ | No historical sample delivery |
| Predicted samples | ❌ | No prediction or correction mechanism |
| Contact geometry | ❌ | Contact width and height are missing |
| Reusable ink component | ❌ | Drawing logic lives in pen-demo |
| PDF handwriting | ❌ | No ink annotation persistence |
| Metta digitizers | ❌ | Needs Vesper HID and compositor integration |

### Specific implementation shortcomings

I also found several issues worth fixing independently of hardware availability.

- Tooltip handling still assumes mouse ID zero. tooltip.rs:84 checks capture(0), so captured pen movement could incorrectly trigger tooltips.
- Hover is still singular. The dispatcher tracks one hover pointer. Concurrent pen and mouse hover can interfere.
- Headless replay is incomplete. Rust tests can inject pen events directly, but the scripted headless runner still exposes basic taps without stylus measurements.
- The demo retains one paint layer per segment. It also clones the accumulated layers during frame construction. Long drawing sessions will become increasingly expensive.
- The eraser paints over strokes using the background color. It cannot actually remove ink.
- Multi-touch routing doesn't provide multi-touch gestures. Pinching, rotating, panning and distinguishing drawing from navigation remain application concerns.

I'd address these through a dedicated input follow-up.

## 2. Framework implementation gaps

These are the most significant remaining framework-level gaps I found.

| Area | Remaining work | Priority |
|---|---|---|
| Gesture recognition | Shared gesture arbitration, long press, drag, pinch, rotation, multi-touch and cancellation | High |
| Text editing | Large structural edits, incremental Markdown parsing, accessibility activation costs | High |
| Native accessibility | Real screen-reader navigation, selection, tables, IME integration | High |
| Mobile hosts | Native editing, clipboard, accessibility, file access, scrolling and Android GPU | High |
| Flutter adapter | Remaining layout equivalence and specialized constraint policies | Medium |
| Localization | Weblate round trip, native-speaker review, localized spoken output | Medium |
| Hot reload | Linux and Windows verification, repeated patch memory consumption | Medium |
| Declarative adapters | Comprehensive equivalent behavior and resource comparisons | Medium |
| Browser | General DOM renderer, native browser integration | Medium |
| A2UI | Catalog completeness, incremental invalidation and virtualization | Medium |
| PDF | Ink, large-document performance and annotation history | Medium |
| Mermaid | Layout quality, upstream parity, gradients and scaling | Medium |

## 3. Performance debt

The most actionable outstanding measurements are from phase 35.

| Workload | Recorded p99 | Assessment |
|---|---:|---|
| Editing delimiters with accessibility | 3.98 ms | ✅ |
| Soft line breaks with accessibility | 4.26 ms | ✅ |
| Paragraph break and undo | 37.63 ms | ❌ |
| Paragraph break and undo with accessibility | 39.48 ms | ❌ |
| Switching accessible editing mode | 41.96 ms | ❌ |
| Local ECS reparenting | 1.05 ms | ✅ |

The structural editing results particularly stand out. Disabling accessibility barely improves paragraph break performance, suggesting that the underlying document processing deserves investigation separately.

Other outstanding measurements include:

- Dense layout changes at 100k entities.
- Inherited property propagation.
- Linux Vulkan and Windows DX12/Vulkan presentation.
- Long-running hot reload memory consumption.
- Shipping profile selection.
- Input-to-presentation latency and power consumption.

I'd leave the accepted macOS resize behavior and Raspberry Pi software-rendering performance alone.

## 4. Metta integration

The first hardware milestone is successful. The remaining work is primarily platform development.

| Capability | Status |
|---|---|
| no_std framework execution | ✅ |
| Software rendering on physical Pi | ✅ |
| Physical keyboard and mouse | ✅ |
| Two independent clients | ✅ |
| Dropped input recovery | ✅ |
| Physical USB passthrough through QEMU | Unverified |
| Process termination and relaunch | Awaiting Vesper |
| Surface reclamation and recycling | Awaiting Vesper |
| Resize negotiation and replacement | Awaiting Vesper |
| Touchscreen and digitizer support | Outstanding |
| Native GPU rendering | Future |
| Presentation feedback and fences | Future |
| Cross-process embedding | Future |

The future plan also contains earlier integration instructions that are now obsolete following phase 49.

## 6. Recommended next steps

| Order | Proposed phase | Purpose |
|---|---|---|
| 1 | Pointer input completion | Fix remaining mouse assumptions, headless replay, historical samples and contact geometry |
| 2 | Desktop accessibility verification | Close the long-standing native verification gaps |
| 3 | Performance follow-up | Structural editing, accessible mode switching and dense ECS updates |
| 4 | Android input integration | OnePlus Pad, stylus measurements, palm rejection and native services |
| 5 | Gesture recognition | Reusable gesture arbitration and multi-touch support |
| 6 | Ink and handwriting | syna-ink, pressure-sensitive brushes, efficient retained strokes, actual erasing and undo |
| 7 | PDF ink annotations | Exercise the reusable ink implementation in a real application |
