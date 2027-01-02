# Phase 50 — Desktop accessibility

Follow [framework ownership](../adr/0035-accessibility.md), [reader preferences](../adr/0044-accessibility-preferences.md) and [lazy providers](../adr/0071-lazy-accessibility.md). Keep shared behavior in components, platform translation in the backend and workflow policy in applications. Track hot reload separately.

## 50.1 — Portable conformance

Audit widget semantics, application overrides, action routing and incremental AccessKit updates. Exercise real Syna components without a display. Compare independently expected names, roles, state, focus and navigation order with the delivered tree. Cover Markdown tables, virtual list recycling, menu dismissal and editor selection. Reuse existing fixtures and record gaps by owner.

**Check** Run `cargo test -p syna-a11y -p syna-widgets -p syna-markdown-view -p syna-a11y-accesskit`. Ensure obsolete actions fail and a focus change reaches the consumer. Record which checks still require native input or speech.

## 50.2 — macOS and VoiceOver

Run `cargo test -p syna-a11y-accesskit --test native_table` on macOS. Launch `cargo run -p markdown-window-ecs` and `cargo run -p list-window`. Inspect the native hierarchy and invoke actions. Toggle VoiceOver in place, including while editing.

**Check** Navigate past headings, links and paragraphs without silent stops. Traverse every table cell both ways and hear correct coordinates and content. Verify list totals after recycling, menu state and focus on return. Check reader changes preserve selection and switch arrow behavior.

### Reproduce the macOS checks

Run `just macos-a11y` from the workspace root with a logged-in desktop, English demo labels, Xcode command line tools and Accessibility permission for the calling terminal. The [Swift check](../../../crates/syna-a11y-accesskit/tests/desktop.swift) launches three debug apps in sequence and closes only those processes. Keep their windows active during the run. It sends targeted keys and AX actions and leaves system settings unchanged.

On 2026-12-31, macOS 27.3.1 (arm64), the three app checks passed three consecutive runs and the full recipe passed with VoiceOver off. The focused Rust suites passed 88 tests with five ignored. The live harness waits for the main window to become active and sends Shift transitions separately from the affected keys.

- Markdown exposed 12 correctly ordered cells with distinct row and column ranges, one readable child per cell and no blank static text. AX focus traversed the grid in both directions and reached the link. Selecting Vega in the editor survived Tab and Shift-Tab.
- Chat exposed the first and last of 100,000 messages. The menu distinguished enabled Save from disabled Remove from saved. Saving, reopening and dismissing restored the logical row.
- UI Editor exposed Blink caret as a checkbox and AXPress toggled it both ways. The [AppKit harness](../../../crates/syna-a11y-accesskit/tests/native_table.rs) also checks both values and activation for checkbox, radio and tab controls.
- The [winit observer](../../../crates/syna-host-winit/src/voice_over.rs) uses NSWorkspace key-value observation. A notification wakes the loop, which reads the system preference on the UI thread and requests redraw if the effective preference changed. The subscription test checks initial delivery and teardown.

### VoiceOver enabled, 2026-12-31

The full recipe passed on the same Mac with VoiceOver running. A separate AX focus request initially failed on the outline. All Markdown adapters now focus the sidebar and select the requested heading without activating it. The shared regression passed in ECS, Flutter and native declarative readers.

In the live ECS window, focusing and pressing Reading the sky reached the heading. From Target, plain Right, Down, Right, Left and Up reached Direction, Overhead, Naked eye, Overhead and Direction. The chat and UI Editor checks passed too. The UI Editor once exceeded the four-second startup wait. The harness now allows 20 seconds for startup and keeps the four-second action deadline.

With four seconds between plain arrows, the listener confirmed cell values but no column numbers. An experiment focusing AXCell directly reached Target and Direction in AX, but the caption panel showed the table interaction prompt with the cursor around the entire table. The window lost focus before the next check. Restored static text focus.

During native VoiceOver interaction, the caption panel and cursor agreed on “column 1 of 3 Target” and “column 2 of 3 Overhead”. The listener confirmed column announcements but heard no row numbers. The macOS adapter now exposes AXIndex on each indexed row in addition to the cell ranges. The live AX check verified all four row indices and twelve cell ranges. After this change, Control-Option-Down still announced only “Binoculars” on the third row.

**Row selection before VoiceOver interaction.** The native NSTableView showed two distinct behaviors.

- Control-Option-Down from the window controls reached the table. Plain Up/Down moved the row highlight and VoiceOver read the whole row. The first announcement included “Row 1 of 4 Target Direction Instrument, selected”. The next was “Vega Overhead Naked eye”.
- Control-Option-Shift-Down entered cell navigation. The third row remained highlighted across all three columns while the VoiceOver cursor outlined only the first cell and the caption read “Lagoon Nebula”.

The [shared view](../adr/0034-markdown-tables.md#whole-row-selection-in-reading-mode) now selects rows at table focus. With VoiceOver enabled, the native test requested AX focus on the table, verified a single selected row, moved down twice and back twice, and verified that cell focus preserved the selection. The reader regression checks the theme highlight, selection and both document boundaries. The AX focus request skips VoiceOver cursor movement from window controls.

These results verify native focus and state with VoiceOver running. The scripting interface did not return the last phrase and system audio capture was unavailable. No live toggle was performed.

**Speech follow-up.** Entering the Syna table announced all column positions and repeated the first cell. Subsequent cell reading was fine. Plain row changes were silent. An AXObserver confirmed that both NSTableView and Syna emitted AXSelectedRowsChanged on every move. The adapter now uses AXTableRow for grid rows, exposes selection through AXSelectedRows and avoids duplicating the text child’s value on the cell. The native regression checks notification delivery as well as selection and focus. Manual Up/Down after the interaction hint finished remained silent. The adapter now requests an explicit announcement when a row becomes selected while the same read-only single-selection grid retains focus. The listener confirmed “Row 1 of 4” on entry and full row contents on subsequent moves, consistent with the AppKit comparison. During six manual moves, AXObserver recorded one AXAnnouncementRequested per AXSelectedRowsChanged. The desktop regression checks the exact row text on four moves.

**Table entry verified.** Syna initially announced each column position during the row summary. A concise row title had no effect and was removed. Matching AppKit’s AXTitleUIElement relationship alone also left the extra column positions in place.

Syna now exposes AXSelectedCells and supports AXCellForColumnAndRow. The live AX check matched all twelve coordinates and the three selected cells to the existing row children. With the first row selected, the user confirmed that Control-Option-Shift-Down produced the same caption in Syna and NSTableView. Both read “In table, Row 1 of 4 Target Direction Instrument, selected, column 1 of 3 Target”. VoiceOver gives the column position only when it repeats the focused cell.

### Remaining speech checks

With the reader open, compare plain Down in scrolling and reading modes. Toggle VoiceOver while idle and again with editor text selected. Verify selection, caret and focus survive. Listen for silent stops, duplicate speech, correct table coordinates, checkbox state, list totals and disabled menu items. Record spoken results separately. The automated checks cannot hear VoiceOver.

## 50.3 — Native editing

In the Markdown editor and a shared text field, select mixed RTL, emoji and combining text. Copy and paste across applications. Use a real IME to compose, update, cancel and commit. Scroll, resize and switch focus during composition.

**Check** Verify spoken selection, clipboard contents, caret ranges, candidate placement and focus recovery. Repeat on each desktop as it becomes available.

### macOS editing checks, 2026-12-31

The adapter now routes writes to AXSelectedText through ReplaceSelectedText. The native selector test passed for single-line and multiline fields, including read-only rejection. Run `cargo test -p syna-a11y-accesskit --test native_table`. The shared editing trace also passed preedit updates, resizing, cancellation with the original emoji selection intact, and commit. Run `cargo test -p syna-markdown-view --test shared_editing`. This trace supplies composition events directly.

On macOS 27.3.1 with VoiceOver off, `just macos-a11y` passed. The temporary Markdown editor and Find field accepted Hebrew, an emoji and a decomposed accent. The harness verified UTF-16 contents, caret offsets, selection, restoration and focus after Escape. The separate `swift crates/syna-a11y-accesskit/tests/desktop.swift --replace-clipboard` run passed in both fields. This opt-in check overwrites the general clipboard. The Swift process reads the Command-C result and supplies different text for Command-V.

On the Мефодица Бирмана Est layout, run `swift crates/syna-a11y-accesskit/tests/desktop.swift --acute-shift-option-slash`. Shift-Option-/ starts a pending acute accent. Moving accessibility focus to View document initially left Markdown stuck in composition. Cancelling the preview on focus loss restored the selection, but typing e after returning still produced é in both fields. The macOS host now discards the input context’s marked text when disabling IME input. Both fields restored the eight-unit selection and accepted plain e. A fresh accent followed by e committed é once. A separate resize during composition also preserved the pending accent and committed é in both fields.

**Dead-key Backspace, 2027-01-01.** With a pending acute accent, Escape followed by e produced ´e in both Syna and a native NSTextView. Backspace followed by e produced e in NSTextView and ´e in stock winit 0.30.13. AppKit committed the accent without calling `deleteBackward:`. The app received a Backspace release without the press.

[Upstream PR #4978](https://github.com/rust-windowing/winit/pull/4978) forwards plain Backspace on that preedit-to-commit transition for keyboard layout input sources. Syna uses the [0.30.13 backport](https://github.com/metta-systems/winit/commit/e58435ca396f1cb0e7f65b03d24cd701f4aedcc9). The accent check covers an existing selection and a collapsed caret in Markdown and Find. When adopting a release with this fix, remove the winit and associated dpi patches together, refresh the lockfile and rerun the accent check.

**Remaining checks.** Listen to VoiceOver selection feedback. Exercise a candidate-based IME through composition updates, cancellation, commit, scrolling, resize and focus changes. Check the candidate window follows the caret. The keyboard dead key checks do not exercise a candidate window.

## 50.4 — Linux and Orca

Repeat 50.2 and 50.3 using an AT-SPI inspector and Orca. Evaluate a reliable reader signal. Exercise explicit overrides and the unknown fallback independently.

**Check** Compare native roles, actions and speech with the same scenarios. Document desktop session, IME and any limits on automatic switching.

### AT-SPI adapter checks, 2027-01-01

`cargo test -p syna-a11y-accesskit --lib atspi_tests` passed four tests on macOS using the Linux role mapping and `accesskit_atspi_common` 0.21.2. The tests exercise the adapter before D-Bus transport. On Linux, five tests passed with the [local patches](../adr/0034-markdown-tables.md#linux-table-navigation), including spanning cells and out-of-bounds rejection.

- Markdown exposes table, row, header and cell roles. The portable focus request reaches the text child. AT-SPI now presents a single focus stop on a cell when that child repeats its value. Editing retires the table, and AT-SPI character offsets round-trip a mixed Hebrew, emoji and combining-mark selection and a collapsed caret.
- The list reports one-based `posinset` and full `setsize` across Home, End and Home. Retired nodes become defunct.
- Menu dismissal restores focus. Disabled items expose no action. Checkbox, radio and tab states remain available through explicit reader overrides and a return to unknown.

### Linux D-Bus and Orca verification, 2027-01-01

Ubuntu 26.04.1 LTS, Orca 50.2, AT-SPI 2.60.4, AccessKit Unix 0.24.2,
Speech Dispatcher 0.12.1. The host used GNOME Wayland and IBus US English.
The checks used a separate Xvfb X11 display, session bus and clipboard,
English labels and Mesa software Vulkan. Orca logged generated speech with
audio directed to the ALSA null device. No listener evaluated playback.

Run [`just linux-a11y`](../../linux.md#verify-accessibility) for the three
demo windows. The [inspector](../../../crates/syna-a11y-accesskit/tests/linux.py)
uses libatspi over D-Bus. Compare its assertions with the separate speech
report. Before the adapter changes, the recipe passed its original AT-SPI
assertions twice. Table navigation and spoken totals failed in both runs.

| Scenario | AT-SPI observations | Orca observations |
|---|---|---|
| Markdown | The initial adapter exposed only Accessible and Component on the table. The patched adapter exposed Table and TableCell, all twelve coordinates, spans, header relationships and the selected first row. The inspector traversed all cells both ways. | Alt+Shift+Right, Down, Left and Up initially left focus on Vega. They now reach Overhead, South, Lagoon Nebula and Vega. Orca generated coordinates (2, 2), (3, 2), (3, 1) and (2, 1). |
| Reading | Focus moved from the heading to the Summer Triangle paragraph, the observing log link and back to the paragraph. Offscreen focusable nodes now expose Component so GrabFocus can bring them into view. | The log includes both paragraph readings, “observing log” and “link”. The check never opens a URL. |
| Recycled chat | Home, End, Home returned `posinset` 1, 100000, 1. Both the list and each focused item expose `setsize` 100000. | Orca 50.2 queries the list in `_generate_number_of_children`. Announcements changed from 6, 7 and 6 items to 100000 on every visit. |
| Message menu | Shift+F10 focused Save. Remove from saved was disabled without an action. Save restored focus to message 1. Reopening focused Remove from saved. Escape returned to message 1. | The menu, enabled command and changed saved status were announced. No conclusion about speech for a disabled command. |
| UI Editor | Blink caret changed from unchecked to checked and back via its action. | With a one-second pause after focus, Orca announced the name and role, then each change once. Without the pause it merged initial focus with the first change. It identified Lorem ipsum as a separate unchecked checkbox. |

**Table speech retest.** The final `just linux-a11y` run passed. For the
four Orca navigation commands, the speech log contained each destination
once with its coordinates. Reporting focus on the cell suppressed a repeat
from the identical label. Passive rows retain Selected when highlighted.
Removing Selectable from these rows stopped Orca generating an empty
ancestor and saying “blank” on vertical moves.

**Editing.** In Markdown source, selecting Vega returned [836, 840).
Pasting `אב 🦀 é` (final U+0065 U+0301) from xclip, selecting and copying
it back returned the original seven Unicode scalars. Tab and Shift+Tab
restored [836, 843) in Markdown and [0, 7) in Find. Collapsing the caret
at 840 and 4 respectively removed the selection. Escape returned focus
to Markdown. Orca logged copy and paste feedback and the selected Find text.

**Reader signal.** In a separate run, stopping and restarting Orca while
the Markdown text was selected preserved focus, range and caret 843.
`org.gnome.Orca.Service` gained and lost its session-bus owner with Orca.
An inspector alone did not own it. `IsEnabled` stayed true and
`ScreenReaderEnabled` stayed false. This establishes a positive signal
for this Orca version only. Keep the [unknown fallback](../adr/0044-accessibility-preferences.md#detection-limits)
when the reader cannot be identified. No automatic switching was added.
The Rust tests exercised active and inactive overrides and reset to unknown.

**IBus XIM.** A separate private X11 run used IBus 1.5.34~rc2 with
`table:cangjie5` and Orca. In Markdown before “from the volcanic” and
in empty Find, type `a` then `a` again. The preedit changed from 日 to 昌.
Resize while composing, scroll the document, then cancel with Escape.
Both fields recovered their original contents and offsets. Repeating and
pressing Space committed 昌 once. Moving AT-SPI focus to Use dark theme
dropped a new pending 日. Returning to the field preserved the committed
text and allowed a fresh composition.

**Candidate placement remains open.** After a wheel step the caret moved
up 88 pixels. Increasing window height from 610 to 740 pixels moved Find down
130 pixels. The open candidate window stayed in place until a new composition.
A second run traced the host caret and the private IBus panel's
`SetCursorLocation` calls. Source y changed from 92 to 4 and Find y from 562
to 692. Winit 0.30.13 processes queued XIM positions on the next X event.
Extra pointer motion delivered the new position but the panel still did
not move. The [IBus GTK panel](https://github.com/ibus/ibus/blob/main/ui/gtk3/candidatepanel.vala#L157-L166)
stores the rectangle and positions its window during size allocation.
Preserve the current composition when investigating this further.

**Glyph coverage.** The Linux Markdown demos now append available standalone
CJK faces through the host helper. With Droid Sans Fallback installed, the
Cangjie retest showed 昌 in the source editor in place of a missing-glyph
box. The cancel, commit and focus recovery checks passed again with Orca.

**Still open.** Verify native GNOME Wayland, audible output, radio and tab
groups, reader switching on other versions and the open candidate window.
The X11 run does not establish Wayland behavior.

## 50.5 — Windows and UI Automation

Repeat 50.2 and 50.3 using UI Automation inspection and NVDA or Narrator. Check text ranges, table navigation and live switching, including unknown status.

**Check** Record native actions, spoken output and any differences between readers tested. Add regressions at the layer responsible for each failure.

## 50.6 — Uvvy and desktop sign-off

Use the [separate Uvvy checkout](../adr/0109-uvvy-repository.md) with the tested Syna revision. Navigate conversations, receive messages, compose and send, then restore focus. Repeat chat and Markdown regressions across hosts.

**Check** For each scenario record revision, OS, reader version, input method, steps, expected and observed behavior, and outstanding issues. Report portable, native API and speech results separately. Leave untested combinations open. Track activation cost in phase 51.

## 50.1 audit and handoff

The macOS debug run on 2026-12-31 passed 35 focused tests and the native selector harness. One manual timing test was ignored. The table fixture checks four rows and three columns, then sends focus requests to Northeast, Wide lens and Vega. The menu fixture moves focus from Save to Copy, dismisses the menu and rejects the retired command. The editor fixture preserves an emoji selection across a preceding line split. Live speech remains unverified.

| Surface | Automated evidence | Remaining work |
|---|---|---|
| Preferences | [UI tests](../../../crates/syna-widgets/tests/accessibility.rs) cover independent overrides and unchanged semantics. [winit](../../../crates/syna-host-winit/src/lib.rs) supplies system state. | Verify live switching on macOS with VoiceOver. Linux and Windows return unknown. Keep tree activation separate from reader detection. |
| Reading | [Markdown tests](../../../crates/syna-markdown-view/tests/accessibility.rs) cover isolated mounts and pinned focus. [Consumer tests](../../../crates/syna-a11y-accesskit/tests/updates.rs) exercise a real Markdown table between paragraphs, including a blank cell. | Check spoken traversal on macOS, Linux and Windows. |
| Lists and menus | Consumer tests exercise 100,000 logical items, retired IDs, disabled commands, focus changes and dismissal. [Chat](../../../examples/list-window/src/accessibility.rs) supplies command policy and translations. Shared providers and routing live in [widgets](../../../crates/syna-widgets/src/accessibility.rs). | Verify actual speech after recycling and dismissing menus. Check the macOS button fallback announces position once. |
| Editing | Consumer tests cover incremental IME updates and selection across line edits. The Markdown app delegates document and Find requests to their component owners. | Real IME, clipboard and spoken selection remain open in 50.3. |
| Buttons and tooltips | [Tooltip tests](../../../crates/syna-widgets/tests/tooltips.rs) check a single help property and focus after Escape. The menu test checks that disabled items reject both focus and activation. | Check help is spoken once on each desktop. |
| App Center | The [compact review test](../../../examples/app-center/src/checks.rs) checks the package label and enabled Cancel and Update actions. Run `cargo test -p app-center manage_groups_updates`. | Verify the transaction review with Orca on Linux. |
| Form controls | [ADR 0127](../adr/0127-selection-semantics.md) adds explicit roles. [A2UI](../../../crates/syna-a2ui/tests/surface.rs) checks selection before and after activation. AccessKit and web tests distinguish unchecked from absent state. | Verify spoken names, roles and state changes on each desktop. Check grouping and keyboard traversal for radio sets and tab strips. |

### Reproduce selection checks

Run `cargo test -p syna-widgets -p syna-declarative -p syna-a2ui -p syna-a11y-accesskit -p syna-a11y-web -p ui-editor`.
For a live check, run `cargo run -p ui-editor` and toggle **Blink caret**.
Confirm the reader announces a checkbox, its name and each state change once. Inspect **Lorem ipsum** on a text sample independently.
