# 0044 — Portable accessibility preferences and behavior ownership

Accepted 2026-12-19 · [Phase 30.1](../plan/30.1-accessibility-preferences.md)

## Decisions

1. **1A** — Define `AccessibilityPreferences` in [syna-a11y](../../../crates/syna-a11y/src/lib.rs). Expose effective preferences through each `Ui` so components can read them even without a native semantic window.
2. **2A** — Distinguish `Active`, `Inactive` and `Unknown`. An explicit per-UI override wins until cleared. Hosts continue updating the underlying state. This replaces the [phase 30](0043-keyboard-navigation.md) AccessKit activation fallback. Inspectors can request a tree, and screen readers can be present without an active tree. Publish semantics in every state.
3. **3A** — Components own adaptive navigation. The dispatcher continues routing input and managing focus scopes.

## Ownership after phase 31

**Only application-specific behavior belongs in applications.** After [phase 31](../implementation-plan.md#31-component-authoring), audit the examples and refactor shared accessibility behavior into reusable UI components or `syna-a11y`. Put document reading, list navigation and editor behavior in their respective components. Put cross-component accessibility rules and portable preferences in `syna-a11y`. Keep platform detection in host backends under [ADR 0035](0035-accessibility.md). Apps retain their content, commands and product-specific bindings.

## Detection limits

- macOS exposes [VoiceOver running status](https://developer.apple.com/documentation/appkit/nsworkspace/isvoiceoverenabled).
- On Linux, [AT-SPI ScreenReaderEnabled](https://wiki.freedesktop.org/Accessibility/AT-SPI2/) describes session autostart. It cannot reliably establish whether Orca is running.
- On Windows, [SPI_GETSCREENREADER](https://learn.microsoft.com/en-us/windows/win32/winauto/screen-reader-parameter) describes a textual information preference. Narrator does not set it.

Linux and Windows return `Unknown` pending reliable host integration. Application and test overrides work on every host. Unknown preserves standard keyboard behavior.
