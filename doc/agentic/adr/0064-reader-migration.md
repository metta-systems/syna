# 0064 — Reader ownership, presentation and layout

Accepted 2026-12-19 · [Phase 32.6](../plan/32.6-markdown-migration.md)

- **1A** A mounted screen retains an immutable shared registry through Arc. A borrowed registry forces application construction to outlive the runner. Registrations containing signals belong to the same UI world.
- **2A** Both hosts publish watched visual bounds through the portable presentation contract. Native hit testing and semantics follow successfully presented frames. Headless checks use the reference scene. Applications do not hold worker handles.
- **3A** Reserve footer space with grid tracks and span the outline across rows. The document receives the allocated slot through AfterLayout. Footer policy belongs to composition and would be misplaced on MarkdownView.
