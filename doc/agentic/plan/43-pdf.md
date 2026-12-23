# Phase 43 — PDF viewer and annotations

[ADR 0093](../adr/0093-pdf.md) · [Component guide](../../component-authoring.md)

1. **Document engine.** Load bytes, expose mixed page sizes, rasterize at
   bounded scales and check export feasibility. Verify annotations and a
   page edit by reopening the result. Test invalid inputs and rotated crops.
2. **Viewport and rendering.** Schedule visible pages and bounded overscan
   off the UI thread, retain previews during zoom and reject obsolete work.
   Check memory limits, eviction, replacement and cancellation.
3. **Reusable view.** Implement continuous scrolling, fit width, fit page,
   pointer-anchored zoom and navigation in `syna-pdf-view`. Check mixed
   page sizes and state preservation across resizes.
4. **Document interactions.** Exercise search, selection, copy, accessible
   reading order, internal links, annotation creation, undo and export.
   Check Unicode, page boundaries and saved annotation positions. Evaluate
   editing existing content separately from page edits.
5. **Application.** Use `pdf-window` for opening and saving copies, toolbar,
   outline and thumbnails. Exercise the same component in headless replays.
6. **Verification.** Compare page fidelity, startup, binary size, CPU frame
   times and resident memory on long and image-heavy documents. Record
   unsupported features and distinguish display tests from CPU timings.

## 43.1 — Document engine

[Document](../../../crates/syna-pdf/src/lib.rs) uses Hayro 0.10 for pages
and CPU rasterization. Text and export lazily load lopdf 0.48. Neither
backend appears in public signatures. Pages are zero-based. Annotation
bounds use displayed page points from the top left. The inverse page
transform accounts for crop offsets and rotation.

Run `cargo test -p syna-pdf`. The [fixtures](../../../crates/syna-pdf/tests/document.rs)
generate mixed page sizes, a rotated crop, an indirect annotation array
and a pair of pages sharing one content stream.

- Rendering checks white background, scaled color placement, invalid
  documents, invalid scales, page bounds and a one-byte budget shortfall.
- Export a printable square with a Unicode comment. Add another, reopen
  the PDF and check both appearance streams at known pixels. Rotate the
  page and check the new coordinates. Existing annotations survive.
- Replace a unique, complete text run. Detach the content stream first
  to avoid changing other pages. Check extracted text after reopening
  and reject partial matches and unrepresentable glyphs. The test checks
  that the raster changes while the blue graphic survives.

### Limits

Use trusted fixtures. Output byte limits cover RGBA pixels only. Hayro
can consume additional time and memory while interpreting a document.
Text extraction uses a 32 MiB decompression limit and returns stream order
without OCR or glyph coordinates. Editing clones the object model and
rewrites a copy. It can invalidate signatures and must never be treated
as redaction. Positioned text arrays and inline images are excluded from
run replacement. A successful replacement does not guarantee visual fit.
General text reflow, font substitution and arbitrary content editing
remain outside this milestone.

### Findings for 43.2

The backend probe rasterized a 64 × 64 region at 2× directly with
`hayro::render_into`. Every pixel matched the corresponding region of
the full rotated page, including its annotation. This checks one fixture.
Look for seams on glyphs, images and transparency before adopting tiles.

Hayro 0.10, the Syna renderer and headless captures now share
`vello_cpu` 0.4. Moving the workspace to 0.5 separately would reintroduce
a second CPU renderer. Revisit when Hayro accepts the newer version.

Reuse [viewport prefix sums](../../../crates/syna-layout-viewport/src/heights.rs)
and [window-local dispatch](../adr/0063-window-loopers.md). Named assets
currently live for the lifetime of the window. Avoid registering a new
permanent image for every page and zoom level.

## 43.2 — Viewport and rendering

[PdfViewport](../../../crates/syna-pdf-view/src/lib.rs) takes a bitmap budget
in bytes and a wake hook. Call `open(bytes)` and `update(viewport)` on its
owner. The worker opens the PDF and builds the page index. Schedule `poll()`
on the owner after each wake. A true result requests a redraw. Call `visit`
to obtain drawable layers in paint order. Clip them to the viewport.
Scroll offsets and output rectangles use physical pixels. Page sizes,
page tops and the 12-point gap use PDF points.

[Planning](../../../crates/syna-pdf-view/src/plan.rs) finds the visible
range with `Heights` in document coordinates. It reserves previews with
a 256-pixel long edge, then visible 512 × 512 tiles, then at most one
neighbor preview on either side. Detail stops when the budget runs out.
An update that cannot fit all visible previews returns an error. Reuse
the current previews across zoom changes.

The [worker](../../../crates/syna-pdf-view/src/worker.rs) accepts one job
at a time. New scroll and zoom requests replace pending work. A result
must still match the active page, scale and region. Opening another
document retires even an identical tile key. Cancellation cannot interrupt
a running Hayro call. Dropping the owner closes its mailbox without
waiting for that call.

### Checks and limits

Run `cargo test -p syna-assets -p syna-pdf -p syna-pdf-view`.

- [Cache tests](../../../crates/syna-assets/src/cache.rs) check LRU eviction,
  invalid replacements, accounting and pixels held by a retained scene.
- [Region tests](../../../crates/syna-pdf/tests/document.rs) reconstruct a
  full page exactly from adjacent strips at 1.5×, including text, an image
  and a translucent overlay. A cropped and rotated annotation matches at 2×.
- [Viewport tests](../../../crates/syna-pdf-view/tests/viewport.rs) cover
  1,000 pages, 100 rapid zoom changes, offscreen exclusion, mixed page
  sizes, edge tiles, cancellation, replacement and recovery. A 131,072²
  pixel page at 128× needed one preview and one detail tile for the tested
  20 × 20 viewport, totaling 1.25 MiB of cached RGBA.

The budget covers cache entries. Interpreter scratch, page metadata, one
in-flight result and references held by the renderer are separate. A
worker thread per viewport is the initial host implementation. Native
input, ECS presentation and frame-rate measurements remain later checks.

## 43.3 — Interactive view

Mount [PdfView](../../../crates/syna-pdf-view/src/view.rs) under a container
with a bitmap budget and a thread-safe wake hook. Allocate its `root()`
through the parent layout. Call `open` with document bytes and `resize`
with the allocated logical surface rectangle and device scale. On each
worker wake, call `poll` on the owner and redraw if it returns true.
Call `unmount` to remove the subtree and retire the worker.

Route focused keys, wheel events and pointer gestures to `handle` (43.4). Continue
routing a captured drag until release or cancellation. Use `action` for
toolbar commands. Page indices start at zero.

- Fit width starts at the top and uses the widest page. Fit page uses
  the selected page. Scrolling keeps the zoom stable. Explicit navigation
  in fit-page mode refits the target.
- Pan with the wheel, arrow keys, middle drag or Space + primary drag.
  Page Up and Page Down select adjacent pages. Home and End select the
  first and last pages.
- Pinch or use Control/Command with the wheel to zoom around the pointer.
  Control/Command with plus or minus zooms around the center. Zero with
  the same modifier restores fit width.
- [PanZoom](../../../crates/syna-layout-viewport/src/pan_zoom.rs) preserves
  the center document point across resizes within the scroll limits.
  An axis smaller than the viewport stays centered. A collapsed surface
  releases layer entities and suspends raster requests.

### Verification

Run `cargo test -p syna-layout-viewport -p syna-host-winit -p syna-pdf-view`.
The [headless fixture](../../../crates/syna-pdf-view/tests/view.rs) waits
for worker replies before capturing pixels. Production UI code must keep
dispatching asynchronously. Replay `magnify 200 130 2` to double the scale
at logical surface position (200, 130). Check mixed page navigation, drag
cancellation, offset clipping, display scale changes and resize anchoring.
Native gesture translation uses synthetic winit events. Physical trackpad
feel remains a check for the standalone viewer.

## 43.4 — Document interactions

[ADR 0093](../adr/0093-pdf.md#434--document-interactions-accepted-2026-12-23)
records the interaction model. The [engine](../../../crates/syna-pdf/src/index.rs)
maps Unicode text to displayed page points. The [worker](../../../crates/syna-pdf-view/src/worker.rs)
prioritizes rendering and visible text over background search. Search visits
one page per job and keeps match ranges. Positioned text stays resident for
visible pages and the current selection. Changing the query retires old
results. Opening a document clears the previous session.

### Host integration

- Route events through `PdfView::handle` with the host clock and clipboard.
  Primary drag selects across pages. Double-click selects a word.
  Control/Command+C copies text. Use `command` for menu copy, undo and redo.
- Register `view.accessibility()` as a provider in `ui.accessibility`.
  Visible text and internal links follow content stream order. Pointer and
  accessibility actions share navigation. Named destinations resolve to
  pages. Explicit XYZ arrays with both coordinates also position the view.
- Call `search`, read `matches` after worker wakes and use `show_match`
  with a zero-based result index. Search is literal, case-sensitive and
  page-local. An empty query cancels it. Text offsets are UTF-8 bytes.
- Call `highlight` for a selection or `annotate` for a rectangle. Edit
  comments or delete marks by index in `annotations()`. These operations
  affect the session overlay. Existing PDF annotations survive export.
- `replace_selection` submits a complete-run replacement. Continue polling.
  A failed verification leaves the previous revision and history intact.
  Successful changes invalidate the raster and text caches. Undo and redo
  replay text edits from the immutable source on the worker.
- Call `export` and collect `take_export()` after polling. Write the result
  to a separate file. Export batches annotations into one serialization.
  The reader application owns file dialogs and unsaved-change prompts.

### Verification and limits

Run `cargo test -p syna-pdf -p syna-pdf-view`. The [engine tests](../../../crates/syna-pdf/tests/document.rs)
check glyph placement and rotated highlight pixels after reopening.
The [view tests](../../../crates/syna-pdf-view/tests/view.rs) cover Unicode
search and comments, cancellation, selection during indexing, clipboard
contents across pages, accessible link actions, keyboard undo, overlay
placement at 2× and rejected and successful text edits.

Reading order depends on the PDF producer. Glyph hit boxes use font advances
and estimated heights. Missing Unicode maps, complex columns and scanned
images can limit extraction. Native speech needs a separate check. History
stores draft snapshots and replays replacements, so long editing sessions
need profiling. The 43.1 restrictions on fonts, shared content, signatures,
reflow and redaction still apply.

## 43.5 — Standalone viewer

Run `cargo run -p pdf-window` for the four-page observation guide or
`cargo run -p pdf-window -- document.pdf` for a local file.
[viewer.syna](../../../examples/pdf-window/src/viewer.syna) composes the
toolbar, sidebar, prompt and registered `pdf-view`. Desktop and headless
hosts drive the same application.

The viewer installs [Yaru](../../../crates/syna-yaru/README.md) colors,
toolbar styles and Ubuntu typography without the Flutter adapter. Replay uses
the bundled font and palette. Desktop builds prefer installed resources.

The viewer uses [responsive runs](../adr/0083-responsive-layouts.md) for
both toolbars. The weighted body grid fills the space between the controls
and footer. Sidebar previews use `fitted-box` to contain each page in its
grid cell. The resize test covers widths of 520, 740 and 1180 logical
pixels while retaining the PDF instance and an unfinished comment.

- Use Control or Command with O to open, F to find and S to save a copy.
  Press Enter in Find to advance. The Sidebar button toggles the panel.
  Pages shows three previews at a time. Outline follows embedded bookmarks.
  Use Earlier and Later to page through either list.
- Select text and choose Annotate. Enter an optional note before Highlight
  or Box. Mark cycles through session annotations. Comment updates the
  selected mark. Replace uses the same field for complete-run edits.
- Save copy requires a new filename. Closing or opening another document
  with unsaved edits offers Save copy, Discard and Cancel. Escape cancels.
  A failed open preserves the current draft. Native dialog paths must be
  valid UTF-8.

### Integration and checks

Enable the `declarative` feature on `syna-pdf-view`, register
`registry.component::<PdfView>()` and call `connect` once before opening
bytes. The mount-time `cache_mib` defaults to 64. Use `request_outline`
and `request_thumbnails(range)` to schedule work. Previews share the main
bitmap budget and yield to viewport rendering. An empty range suspends
sidebar requests.

Enable `file-dialogs` on `syna-host-winit` for native pickers. Call
`HostContext::pick_file` and handle `Event::FileChosen`. Headless hosts
accept queued results through `Hosted::queue_file` and otherwise cancel.
Call `cancel_close` during `CloseRequested` to defer closing until the
user decides.

Run `just -f Justfile.testing pdf-headless` to compare two replays and write captures under
`target/pdf-window`. Run `cargo test -p pdf-window -p syna-pdf -p syna-pdf-view`
for picker, history, file, outline and preview checks. Use
`cargo run -p pdf-window -- --smoke` to close after presentation.

## Toolbar icons

[ADR 0095](../adr/0095-svg.md) covers symbolic button icons. The viewer
uses the [Yaru resolver](../../../crates/syna-yaru/README.md#symbolic-svg-buttons)
with 18 [bundled SVGs](../../../examples/pdf-window/assets/icons/). The
[Open symbol](../../../examples/pdf-window/assets/icons/syna-open-object.svg)
moves a diamond into a viewing frame. The caption stays visible.

The 33-step headless replay passed twice. Button tests cover live captions,
missing icons and fractional scaling. A temporary Yaru theme verifies lookup
precedence, tint, cache reuse and malformed SVG fallback. Installed Yaru
resources on Ubuntu and native screen-reader behavior still need checking.

On macOS, debug headless PDF binaries measured 86,437,080 bytes before
and 91,451,528 bytes after enabling icons. For a single `viewport 1180 820`
replay command (two app runs per process), three alternating samples gave
median peak RSS of 63.7 and 69.0 MiB and median wall times of 2.14 and
2.24 seconds. Concurrent tests add noise. These timings include the replay
harness and do not estimate release startup or frame costs.
