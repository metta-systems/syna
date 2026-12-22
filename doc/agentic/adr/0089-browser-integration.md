# 0089 — Browser semantics and messages

Accepted 2026-12-22 for [40.3](../plan/40-web.md#403--browser-integration).
Extends [0035](0035-accessibility.md) and [0088](0088-browser-canvas.md).

- **1A.** Project the portable semantic window in `syna-a11y-web`.
  Preserve native DOM identities and route actions through the live Syna
  window. Keep this translation independent of canvas presentation.
- **2A.** Use native input and textarea proxies for selection, clipboard
  events and composition. Syna owns the document, commands, history and
  painted pixels. Measure crossing counts and edit cost in a browser before
  considering native rendering overlays.
- **3B.** Give applications an opt-in typed bridge to their own Messenger
  and emit CustomEvents on the owning canvas. Keep wire types separate
  from internal messages. Defer notifications until Rust returns so page
  listeners can safely reply or unmount.
