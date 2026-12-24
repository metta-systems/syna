# 0103 — Retained vector images

Accepted 2026-12-24 · [Phase 46](../plan/46-svg-images.md) · [SVG icons](0095-svg.md)

1. Use one revisioned image handle for bitmap and vector sources. Separate
   components would duplicate binding and reload behavior.
2. Share a portable display list per source, with one scene visual per
   instance. Existing paint layers lack multi-stop gradients and general
   stroke styles. Keep source geometry independent of arrangement and scale.
3. Import self-contained SVG through usvg behind the SVG feature. Diagnose
   unsupported content instead of silently switching to raster output.
   Keep the small button icon raster cache independent.
