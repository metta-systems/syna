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
