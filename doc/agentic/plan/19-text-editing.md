# Phase 19 — Edit chat messages

[Host plan](../implementation-plan.md) · [Shared paragraphs](../adr/0012-shaped-text.md) · [Keyed list](../adr/0022-accessible-list.md) · [Commands and focus](../adr/0023-overlays-and-commands.md)

## Starting point

[Text](../../../crates/syna-text/src/lib.rs) caches Parley layouts and publishes glyph runs and logical line ranges. Parley 0.14 already provides cursor hit testing, visual navigation and selection geometry. A cached layout can reflow or be evicted while a published paragraph is still in use.

[Chat](../../../examples/list-window/src/chat.rs) repeats eight message templates across 100,000 keys. An edit must change only the targeted message. The list maintains cumulative heights and destroys offscreen row entities.

## Decisions accepted in [ADR 0024](../adr/0024-editor-commands.md)

- Put portable draft, selection, composition and history in a separate `syna-edit` crate. Keep Parley geometry in `syna-text`, widget presentation in `syna-widgets` and native services in the host.
- Edit the body inline. Store one session by stable message key outside the mounted subtree. Retain the draft and selection through scrolling and restore the editor when remounted.
- Let the application bind Enter to a command. Chat uses `Edit::Commit` and a document can use `Edit::Newline`. Independently, `Lines::Single` disables newline insertion and flattens pasted breaks. `Lines::Multiple` permits breaks and wraps.

## Implementation and checks

1. Share shaped geometry between paint, pointer hit testing, visual caret movement and selection highlights. Verify wrapped lines, empty text, combining marks, emoji, mixed directions, resizing and cache eviction.
2. Implement insertion, selection replacement, deletion and undo/redo. Route Cut, Copy, Paste, Select All, Undo and Redo through `syna-commands`. Inject clipboard operations for tests. A failed copy must preserve cut text.
3. Translate winit input and composition in the host. Render preedit separately from committed text, position the candidate window at the caret and test exactly-once commit, cancellation and focus loss.
4. Compose the editor into the chat row. Keep committed overrides by key, remeasure changed content and update the row height without rebuilding unrelated widgets. Test recycling, deletion, focus restoration and unchanged neighboring messages sharing the same template.
5. Publish accessible editor value, focus and selection. Check the host tree and actions independently from native screen-reader testing.
6. Replay typing and scrolling at 1k, 10k and 100k messages. Measure frame times against 8.33 ms, live entities and binding counts. Compare CPU and Metal output at multiple scales and run the workspace checks.

## Running the demo

Run `cargo run --release -p list-window`. Press F2 on the selected message or right-click and choose Edit. Drag to select text. Shift+Enter inserts a break, Enter commits and Escape cancels. An active IME has first use of Enter and Escape. The demo keeps one draft and stores committed changes in memory until exit.

## Validation results

Run `target/release/list-window --replay` for 200 edits and 600 scroll steps per configuration. The table shows p99 UI time in microseconds, excluding GPU completion and presentation.

| Window | Messages | Typing | Scrolling | Peak mounted rows |
| --- | ---: | ---: | ---: | ---: |
| 640×760 at 1× | 1,000 | 192 | 149 | 8 |
| 640×760 at 1× | 10,000 | 113 | 115 | 8 |
| 640×760 at 1× | 100,000 | 126 | 128 | 8 |
| 400×540 at 1.5× | 1,000 | 100 | 91 | 6 |
| 400×540 at 1.5× | 10,000 | 100 | 90 | 6 |
| 400×540 at 1.5× | 100,000 | 115 | 100 | 6 |

Changing a row height still updates subsequent cumulative offsets in linear time. Mounted rows and bindings stayed bounded across list sizes.

`--gpu-replay` passed CPU and Metal rendering checks for selection, composition and cancellation at both scales. Scrolling through GPU completion took 3.73 ms and 2.54 ms at p99 respectively, within the 8.33 ms frame budget. The native `--smoke` check passed. Clipboard tests use an in-memory implementation. Native IME interaction and screen-reader speech for the editor remain manual checks.

## Emoji fallback

The chat stack originally reported one missing glyph for U+2705 (✅) despite preserving the input bytes. The host now supplies [Noto Emoji Regular](../../../examples/list-window/licenses/NotoEmoji.txt) after DejaVu Sans and Hack, following [ADR 0012](../adr/0012-shaped-text.md). It provides monochrome outlines. Coverage of newer emoji and joined sequences depends on the bundled font. Run `cargo test -p list-window check_mark_emoji` to check the painted paragraph.
