# 0049 — Typed markup for the Markdown reader

Accepted 2026-12-19. See the [design and alternatives](../plan/32.1-language-review.md).

1. **1A** Use scoped immutable expressions, comparisons, conditional values and typed grid tracks. Keep the document mounted across resizes.
2. **2A** Use conditional composition and keyed iteration over a host-supplied visible slice. Preserve surviving identities. Remove stale actions with their rows.
3. **3A** Expose typed component outputs, named Fluent arguments and typed event commands. Rust owns effects, focus, IME, clipboard and persistence. Use the same description in both delivery modes.
