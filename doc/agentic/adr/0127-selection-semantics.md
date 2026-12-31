# ADR 0127 — Selection control semantics

Accepted 2026-12-31 during [desktop accessibility](../plan/50-desktop-accessibility.md). Extends [ADR 0035](0035-accessibility.md).

Choose A. Carry checkbox and radio checked state and tab selection explicitly in the portable tree. An unchecked control reports false. An ordinary button omits checked state. Transient pointer press remains independent.

Keep button activation, focus and disabled handling. Attach control metadata in shared widgets and use it for declarative controls, including A2UI. Keep visual markers out of accessible names. Preserve the underlying choice role when presenting options as chips. Translate state in AccessKit and the web projection and expose it to inspection tools.

Check initial state, activation, retained updates and removal of selection metadata. Spoken output remains a native verification task.
