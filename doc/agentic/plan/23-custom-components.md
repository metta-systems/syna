# Phase 23 — Custom components and Markdown editing

[Roadmap](../implementation-plan.md#native-editing-and-accessibility) · [Reader baseline](22-layout-containers.md#verification) · [Component ownership](../adr/0022-accessible-list.md) · [Commands](../adr/0023-overlays-and-commands.md) · [Editing](../adr/0024-editor-commands.md) · [Modes](../adr/0025-markdown-demo.md) · [Source model](../adr/0028-markdown-model.md)

## Accepted decisions

[ADR 0034](../adr/0034-markdown-tables.md) extends the document view with a grid for each visible Markdown table.

[ADR 0030](../adr/0030-markdown-view.md) records the separate view crate, Ropey storage and inline syntax reveal.

## Implementation sequence

1. **Separate ownership.** Split [Reader](../../../examples/markdown-window-ecs/src/reader.rs) into a document view mounted under a supplied parent and a host that owns the window, outline, services and extraction. Keep state outside recycled rows. Mount two views in one UI, route commands to the focused view and remove one without disturbing the other. Check bindings, owned signals, capture, focus and stale actions after teardown.
2. **Map text positions.** Extend [the parser](../../../crates/syna-markdown/src/lib.rs) with inline style and link ranges. Map UTF-8 source boundaries to display positions in both directions. Define affinity for hidden delimiters, generated list markers, escaped characters, entities and soft breaks. Keep original line endings. The existing [inline editor](../../../crates/syna-edit/src/lib.rs) normalizes CRLF on construction and snapshots whole drafts for undo.
3. **Finish reading mode.** Shape styled runs together so wrapping, drawing, hit testing and selection share geometry. Include styles in cache keys. Exercise emphasis, strong text, code, strikethrough and links. Support pointer and keyboard selection across recycled rows, copy displayed text, Tab through links and activate with Enter. Resolve local anchors and emit external destinations to the host. Expose link actions and text selection through AccessKit.
4. **Edit in place.** Keep selection endpoints in source coordinates across mode switches. Include blank lines and empty documents. Reuse shared editing commands with Enter bound to newline. Handle grapheme deletion, paste, undo, redo and IME. Keep preedit transient and commit it once. Preserve unedited bytes and keep the caret visible during reflow.
5. **Reconcile edits.** Compare against a fresh parse after splitting or merging paragraphs, changing list depth, opening or closing a fence and editing a distant link or footnote definition. Invalidate changed styles and destinations even when visible text is unchanged. Preserve unaffected keys and the visible anchor. Test undo across row recycling and mode changes.
6. **Verify on the host.** Follow [workspace validation](README.md#validation-across-phases). Compare source, selection, geometry, semantics and CPU pixels against a fresh view. Replay retained and full GPU frames at 1× and 1.5×. Check native startup, keyboard, clipboard, IME and resize. Measure typing, parsing, reflow, scrolling and undo memory separately on unique documents at increasing sizes. Report p99 against 8.33 ms and retain chat and counter regressions.

## Host walkthrough

Run `cargo run --release -p markdown-window-ecs` or append `-- path/to/file.md` for a UTF-8 document. Click **Edit** or press F2. Place the caret in **Summer Triangle** to reveal its asterisks. Try a link, a list item, Enter, undo and redo. Esc returns to reading. Changes stay in memory and closing the window discards them. Drag or use Shift with the arrow keys to select. Reading copies displayed text. Editing copies Markdown source.

In reading mode Tab and Shift+Tab traverse links. Enter follows a local heading. The example displays external destinations in the title bar and leaves opening URLs to host policy.

## Component lifecycle

Install fonts on `Ui`, then call [MarkdownView::mount](../../../crates/syna-markdown-view/src/lib.rs) with the parent container and source. Assign its root placement using ECS properties. Supply its logical viewport through `resize` and call `update` before the host's UI commit. Focus the intended view and pass [editor operations](../../../crates/syna-markdown-view/src/editing.rs) and a clipboard provider to `command`. The host owns window input, outline, AccessKit and extraction. Call `unmount` and commit to remove the subtree and clear stale focus.

`source()` exposes committed Ropey data. `document()` includes the current presentation, including IME preedit. Selection is expressed in UTF-8 source bytes. At a shared display boundary upstream affinity selects the preceding span and downstream selects the following one. Generated markers map to adjacent source positions. Only the active inline construct and relevant block syntax expand. Editing also restores visual soft breaks and skipped indentation.

## Verification

The [reader tests](../../../examples/markdown-common/checks/reader.rs) exercise two mounts, binding cleanup, stale links, cross-block selection, clipboard failure, IME history, nested lists, fences, font changes and pixel agreement after reflow and edits. The [viewport regression](../../../crates/syna-core/tests/layout.rs) covers fixed and variable rows clipped inside a larger parent slot. The [snapshot test](../../../crates/syna-markdown-view/src/editing.rs) counted 1,055,047 unique UTF-8 bytes across 100 undo snapshots and the current version of a 1,000,000-byte document. This excludes tree nodes, allocator overhead and parsed data.

### Profiling

Apple M3, macOS arm64, release build on parent `c9ccabb0` with phase 23 changes. Run the same command with `--typing`, `--replay`, `--gpu-replay` or `--smoke`. The typing fixture alternates insertion and backspace for 100 frames in unique paragraphs. It separately times converting the rope to a string, parsing and complete UI updates through extraction. The parser needs contiguous input. A narrow [prose edit](../../../crates/syna-markdown/src/lib.rs) updates offsets and one measured row when the leading text stays unambiguous. Other edits use a full parse with cached heights for retained rows.

| Blocks | Rope to string p99 | Full parse p99 | Plain edit p99 | Delimiter edit p99 |
| ---: | ---: | ---: | ---: | ---: |
| 100 | 0.005 ms | 0.104 ms | 0.162 ms | 0.399 ms |
| 1,000 | 0.013 ms | 0.782 ms | 0.166 ms | 1.229 ms |
| 10,000 | 0.160 ms | 8.364 ms | 0.546 ms | 11.216 ms |

The 10k plain edit took 10.81 ms p99 before optimization. Structural edits at this size still exceed 8.33 ms. The combined typing benchmark peaked at 422,887,424 resident bytes, including independent reference parses. The release executable grew from 18,632,720 to 21,118,528 bytes with the editor, clipboard and extra font faces.

The scroll replay repeats the fixture ten times for 120 measured frames. At 1000 × 760 (1×), CPU p99 was 2.63 ms, UI reflow 0.66 ms and two Metal completion runs 4.47 and 3.66 ms with at most 17 rows mounted. At 480 × 600 (1.5×) these were 1.88, 0.83, 2.82 and 3.19 ms with at most 14 rows. An earlier wide Metal run reached 11.26 ms p99. Sampled retained frames, including reveal, insertion, undo and mode changes, matched full Metal redraws within one channel level.

The native smoke test presented before input at 390 ms, exercised synthetic insertion and Japanese composition and presented the resized editor. Counter and chat CPU traces passed. Clipboard and AccessKit actions were tested programmatically. Physical keyboard input, system clipboard round trips, native IME candidate placement, screen-reader speech and sustained 120 Hz presentation remain unverified.
