# Phase 30 — Keyboard navigation and accessibility

[Host plan](../implementation-plan.md#host-sequence) · [Input](../adr/0014-input-dispatch.md) · [Focus scopes](../adr/0023-overlays-and-commands.md) · [Editing](../adr/0024-editor-commands.md) · [Semantics](../adr/0035-accessibility.md) · [Runner](../adr/0042-headless-runner.md)

## Initial audit

- The [reader](../../../examples/markdown-window-ecs/src/main.rs) sends view-mode Tab directly to [link traversal](../../../crates/syna-markdown-view/src/editing.rs). It wraps at either end, so Tab never reaches Theme, Aa, Edit, Back to top or the outline. The [reader controls](../../../examples/markdown-window-ecs/src/reader.rs) handle pointer and accessible clicks separately.
- The outline mounts a moving range of headings. Holding a row entity across resize or scroll risks losing focus. Narrow windows hide the outline.
- [Chat](../../../examples/list-window/src/main.rs) already scopes menu navigation. Its [script](../../../examples/list-window/chat.kdl) starts with a semantic focus request, dismisses the menu and checks the row. This leaves keyboard entry and menu command execution unproven.
- The [dispatcher](../../../crates/syna-input/src/lib.rs) already supports logical traversal, eligibility and scope restoration. Reuse it and preserve application command policy.

## Decisions

[ADR 0043](../adr/0043-keyboard-navigation.md) records the approved Tab, outline and editor behavior. The [host adapter](../../../crates/syna-a11y-accesskit/src/lib.rs) reports VoiceOver status on macOS and an unknown state on other platforms. AccessKit clients still receive the same semantic tree. [Phase 30.1](30.1-accessibility-preferences.md) moves detection into portable UI preferences and reading behavior into the Markdown component.

## Implementation and checks

1. Record the chosen policies in an ADR. Keep focus traversal and eligibility in Syna. Share control activation across pointer, keyboard and accessibility. Ensure the focused control has visible feedback and its semantic provider reports focus.
2. Exercise forward and reverse traversal, hidden and disabled controls, changing viewport, removal and RTL. Check focus pixels at fixed times and ensure changing focus alone cannot invoke a command. Keep logical order stable across mirrored layouts.
3. Add a deterministic reader adapter to the [runner](../../../crates/syna-host-headless/README.md). Share native key handling, use a memory clipboard and capture outgoing URLs locally. Start with keyboard input only. Visit controls, follow a link, edit text, verify the result and restore focus.
4. Drive chat by keyboard from startup. Select a message, open the menu, skip disabled entries, invoke a command and check focus restoration on dismissal. Recycle the owner and verify stale targets cannot receive actions.
5. Include the scenarios in `just headless`. Compare fresh runs and run [workspace checks](README.md#validation-across-phases). Record VoiceOver and Linux AT-SPI/Orca separately. Portable tree assertions cannot verify speech.

## Verification

Run `just headless` for the four release scenarios. The new scenarios start with keyboard input only.

- The [reader](../../../examples/markdown-common/keyboard.kdl) follows a link, changes theme, enters the editor, leaves and returns to a draft, then verifies forward and reverse traversal in Arabic. The [reader tests](../../../examples/markdown-common/checks/headless.rs) assert the link destination, compare focus pixels, move through a 24-heading outline without scrolling the document and check focus after the sidebar disappears.
- The [chat](../../../examples/list-window/keyboard.kdl) opens a menu, skips the disabled item in both directions, saves the message, reopens and dismisses the menu, then visits the last and first rows. The [adapter test](../../../examples/list-window/src/chat/headless.rs) rejects the old semantic ID after recycling.
- [Key routing tests](../../../examples/markdown-window-ecs/src/reader/navigation.rs) inject all three screen reader states. Down moves to the first block in reading mode and scrolls 44 logical pixels otherwise. Both paths follow the same external link without launching a browser and preserve selection and caret across Tab and Shift+Tab.

On 2026-12-19, `just build`, `just clippy`, all-feature workspace Clippy and formatting passed. `just test` passed 228 tests, including the paint regression, and ran the macOS selector harness with the VoiceOver query. The two example binaries passed 60 tests with all features enabled. Both suites skip the release profiling benchmark. `just headless` verified 95 steps across four scripts, each against two fresh instances.

## Native checks still open

On macOS, toggle VoiceOver while the reader is open. Verify plain arrows switch between scrolling and block or table movement. Check spoken focus through a link, outline, toolbar and editor. On Linux, repeat with AT-SPI and Orca. Linux reports unknown status. Use an explicit override to exercise reading mode until a reliable native signal is available. Automated tests cannot verify speech.
