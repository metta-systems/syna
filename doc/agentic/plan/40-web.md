# Phase 40 — WebAssembly and webpage embedding

Follow [ADR 0075](../adr/0075-follow-up-order.md) and the
[portable host contract](../adr/0055-portable-host.md). Keep browser APIs
outside the World, widgets, layout and application model.

## 40.1 — WASM portability

1. Build the portable dependency graph for `wasm32-unknown-unknown`.
   Inspect the counter, text, CPU renderer, declarative, Markdown and A2UI
   paths. Check the optional GPU backend independently.
2. Audit clocks, threads, blocking waits, fonts, filesystem and native
   dependencies. Replace unnecessary `std` references with `core`.
3. Link and execute a minimal counter without a desktop event loop.

**Check** exercise a retained update and CPU pixels in a WASM runtime.
Record which paths have only compiled. Keep native tests and Clippy green.

### 40.1 results

With the `wasm32-unknown-unknown` target installed, run `just wasm-check`
to check the libraries and link the headless counter. Load
`target/wasm32-unknown-unknown/debug/examples/wasm-counter.wasm` as
`bytes` in a JavaScript runtime and run the replay separately.

```js
const counter = new WebAssembly.Module(bytes);
if (WebAssembly.Module.imports(counter).length) throw Error("Unexpected host imports");
const instance = new WebAssembly.Instance(counter, {});
if (instance.exports.main(0, 0) !== 0) throw Error("Counter replay failed");
```

JavaScriptCore and the native example both passed the same `counter.kdl`
replay. At 440 × 240, Space changed Count from 0 to 1, the CPU images
differed and the host returned to idle. The WASM module had no imports.
The replay uses embedded resources and runs without the threaded render worker.

- Declarative UI, Markdown, A2UI, Flutters and `syna-providers` passed compilation.
  A2UI and the date widget use Chrono's JS clock on web targets. Exercise
  those bindings when packaging the browser app.
- The optional wgpu path compiled. Blocking initialization, device polling,
  readback waits and tracing clocks still need review before browser use.
- Keep frame time under host control. Supply fonts and documents explicitly
  in browser applications. The replay bypasses desktop font discovery,
  filesystem access, native windows and development tooling.

## 40.2 — Browser host

[ADR 0088](../adr/0088-browser-canvas.md) records the CPU canvas choice.
The [host guide](../../../crates/syna-host-web/README.md) covers packaging,
embedding and cleanup. The browser runs the same counter as desktop and
headless. ResizeObserver and a resolution media query wake the host on size
and scale changes. Pending messages, animation and deadlines schedule frames.
Input positions stay in logical CSS pixels.

**Check passed in WebKit.** Run `just web` after setup and open `/check.html`.
The [browser checks](../../../examples/host/web/check.html) exercise synthetic
pointer and Space events, focus, changed pixels, CSS resize, a simulated 1.5×
scale, idle scheduling, cancellation of a pending frame, remount and Escape.
The scale check overrides the ratio during resize. Moving between physical
displays, trusted pointer capture and other browser engines remain unverified.

## 40.3 — Browser integration

Bridge Syna semantics to accessible browser elements. Coordinate focus,
text selection, clipboard, IME composition and JavaScript events with the page.

**Check** inspect the browser accessibility tree, tab into and out of an
embedded surface, edit Unicode text and verify one action per activation.
Test multiple instances and removal of listeners on teardown.

### 40.3 results

[ADR 0089](../adr/0089-browser-integration.md) records the separate DOM
backend, native input proxies and optional typed message bridge. See the
[embedding guide](../../../crates/syna-host-web/README.md) and
[browser checks](../../../examples/host/web/check.html).

- WebKit and headless Chromium passed simultaneous counter and Notes mounts,
  invalid commands, single activation, Unicode and multiline selection,
  composition commit, cancellation and undo, clipboard events and teardown.
- Chromium's accessibility tree exposed Increment as a button and Notes as
  a textbox. Its value changed from `A😀B` to `✅ é✨`. A real Space key
  incremented once. Tab traversed Increment, Unmount, Add five, Notes and
  the page link in Chromium and a native WKWebView.
- macOS denied the external accessibility query. VoiceOver speech, physical
  IME candidates and the system pasteboard remain unverified. Clipboard
  tests use a local DataTransfer. Test larger semantic trees in 40.4.

#### Editing cost

Release WebKit run on macOS, 640 × 240 backing pixels, 10 warmup turns
and 60 measured turns per case. The [replay](../../../examples/host/web/profile.html)
dispatches one or eight synthetic insertions per turn and verifies all
edits arrive in one frame. Each workload keeps the text from earlier turns.

| Starting workload | Edits per turn | Input mean / p95 (ms) | Frame mean / p95 (ms) |
| --- | ---: | ---: | ---: |
| Short | 1 | 0.27 / 1 | 2.50 / 4 |
| Short | 8 | 0.80 / 2 | 3.13 / 4 |
| 4 KiB prefill | 1 | 0.83 / 1 | 3.33 / 4 |
| 4 KiB prefill | 8 | 4.70 / 5 | 2.50 / 3 |

Input includes synchronous editor work. Frame time includes the CPU draw and
queued DOM patch. Both exclude refresh wait and display presentation. The
timer had millisecond granularity. Eight edits with prefill averaged 7.2 ms
combined, close to the 8.33 ms budget. Profile editor reflow and full field
value transfer on document workloads before claiming 120 Hz.

A separate run wrapped WASM imports and exports. Passing action data directly
reduced calls for one insertion plus frame from 21 to 5 (3 exports, 2 imports)
and eight from 84 to 19 (17 exports, 2 imports), including binding glue.
A 10,000-event probe averaged 1.2–1.4 µs per round trip including dispatch,
decoding and a rejected target lookup. This estimates small event overhead
only. Large values and pixel transfers have separate costs.

## 40.4 — Application proof

Run the counter, both A2UI search descriptions and a Markdown reader with
the portable application logic. Supply fonts and documents as web resources.

**Check** compare the browser runs with the existing replays for edits,
streamed results, navigation, focus and rendering. Measure download size,
startup and frame timing separately.

### 40.4 results

The [application launcher](../../../examples/host/web/apps.html) loads one
module at a time. Both search applications retain their original descriptions
and [local producer](../../../examples/common/a2ui_search.rs). The browser
uses the [ECS reference reader](../../../examples/markdown-window-ecs/src/web.rs)
from [ADR 0048](../adr/0048-markdown-applications.md), the same embedded
font set and catalogs, and a separately fetched `sample.md`. The reader uses
the replay's fixed editor gender. Interactive mode respects the page's reduced
motion preference. The replay always reduces motion.

[Run the checks](../../../crates/syna-host-web/README.md#run-the-application-replays)
with `just web-reference` and `just web-profile`. The
[browser replay](../../../examples/host/web/apps-check.js) passed in WebKit
and Chromium.

- Space incremented the counter once. Both searches accepted text edits,
  retained the first result through the delayed sort, kept focus and showed
  details for Wave Studio. Initial and final pixels matched across descriptions.
- The [comparison sequence](../../../examples/markdown-common/comparison.kdl)
  exercised split restore, Find, wheel input, Unicode copy, paste, undo,
  edit/view focus, resize and Arabic layout. Eight of nine native PNGs
  matched exactly in both engines. The split frame differed by three summed
  channel units across 800 × 440 pixels. The check rejects a mean absolute
  RGBA channel error of 0.01 or higher on the 0–255 scale.
- Chromium also exercised pointer search, direct typing and the
  [keyboard sequence](../../../examples/markdown-common/keyboard.kdl) with
  browser Tab traversal. The DOM adapter now distinguishes reading targets
  from Tab stops, retains focus through role replacement and resumes traversal
  after fragment links. Markdown link focus reveals without activating.

#### Release measurements

Medians of three macOS WebKit runs on loopback. Size counts the chosen
module, bindings, imported snippets, page and its application resources.
The gzip column estimates separate compression of each file at level 9.
The local server sent uncompressed files. Module load includes import, fetch,
compilation and initialization with normal browser caching. First paint runs
from mount through the first canvas write, including the frame wait.

| Application | Raw / gzip MiB | Load ms | First paint ms | Resize mean / p95 ms |
| --- | ---: | ---: | ---: | ---: |
| Counter and Notes | 9.42 / 4.15 | 29 | 29 | 4.47 / 6 |
| A2UI JSON | 11.95 / 4.83 | 45 | 37 | 6.13 / 9 |
| A2UI .syna | 12.01 / 4.85 | 41 | 41 | 6.33 / 8 |
| ECS Markdown | 13.34 / 6.00 | 40 | 69 | 11.00 / 13 |

The profile mounts the counter alone from its shared module. After six
warmup frames it alternates width by one CSS pixel for 30 frames at 1×.
Base sizes are 440 × 240, 620 × 520 and 800 × 440. Timing includes CPU
rendering, canvas upload and the queued semantic patch. It excludes refresh
wait and display presentation. **Markdown resize exceeds 8.33 ms** even
at 1×. Profile layout, CPU paint and DOM updates separately before targeting
120 Hz. Check high-DPI surfaces and larger documents independently.

## 40.5 — DOM rendering feasibility

Evaluate direct HTML and CSS rendering separately from the canvas host and
its accessibility bridge. Compare layout fidelity, selection, styling,
native controls, semantics and incremental update cost on the same form.

**Check** record tradeoffs and a recommendation before adding a DOM backend.

### 40.5 results

**Recommendation** — keep the canvas host and semantic bridge. Defer a
general DOM renderer. Native HTML is worth revisiting for form-heavy pages
if browser selection, validation or document flow are requirements. First
prototype a typed control mapping driven by the same retained state and
measure it with the real producer. Decide who owns layout, focus and
selection before introducing another backend.

Run `just web-tools` once, then `just web-dom`. Open
[the comparison](http://127.0.0.1:8080/dom.html?check) at default zoom.
Omit `?check` to interact with both forms. The
[HTML fixture](../../../examples/a2ui-search/web/dom.html) uses the JSON
surface's labels and initial values, the Rust catalog and DejaVu Sans.
It implements this one search flow in JavaScript. Only the canvas runs
the A2UI interpreter and Syna application.

- **Layout and styling.** Matching the theme required explicit padding,
  gaps, line height, button colors and focus styles. In Chromium and WebKit
  the five controls' CSS bounds differed from Syna's semantic rectangles by
  at most 0.016 px at 620 px. At 360 px CSS kept Search on one line and
  shrank the input. Syna gave the field 16 px more and wrapped Search
  mid-word, adding 16.3 px to the button height. Track narrow button sizing
  separately. Bounds agreement does not guarantee matching pixels.
- **Editing and actions.** Both replaced a selected emoji, retained the
  caret and field through repeated edits, kept submit focus and preserved
  the first result through streamed sorting. Both opened the same detail.
  In Chromium, click, Command+A, typing `text`, Tab and Space found Field
  Notes in both. Native HTML also gives ordinary page selection and
  required-field validation. Canvas pixels need explicit selection support
  outside the bridged editor.
- **Semantics.** Chromium's accessibility tree exposed the named textbox
  and four named buttons in each populated form. HTML exposed a heading
  and status via `h1` and `output`. The canvas bridge exposed these as
  static text. Check those roles separately from spoken announcements.

Mean milliseconds per single-character insertion in one release run on
macOS, after six warmups and 30 measured edits per form, at 620 × 520 CSS px.

| Browser | HTML dispatch | Syna dispatch | Syna frame work |
|---|---:|---:|---:|
| Chromium 1× | 0.16 | 0.23 | 2.25 |
| WebKit 2× | 0.53 | 0.33 | 5.97 |

Dispatch includes synthetic input, the native replacement when unhandled
and a layout read. Each Syna edit triggered one callback including CPU
paint, upload and the queued semantic patch. HTML scheduled no application
frame. Browser paint, compositing and refresh wait are unmeasured. These
numbers cannot predict end-to-end latency or the cost of a Syna DOM backend.

## 40.6 — DOM rendering

**Pending.** This follow-up does not block [phase 41](41-ui-importers.md).

1. Render native HTML controls from retained Syna state. Start with absolute
   positioning using Syna layout bounds and translate theme properties to CSS.
2. Patch changed nodes by identity. Synchronize editing, focus and selection
   with Syna and expose each control once in the accessibility tree.
3. Evaluate hybrid rendering where CSS can reproduce Syna layout and canvas
   can handle custom painting. Keep the existing canvas host available.

**Check** run the same unchanged `a2ui-search` application through either
backend without handwritten HTML application logic. Repeat the
[40.5 comparison](#405-results) with the real producer, including narrow
layouts, keyboard editing, semantic roles, streamed results and update costs.
