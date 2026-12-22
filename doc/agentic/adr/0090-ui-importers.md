# ADR 0090 — UI importers and application bindings

Accepted 2026-12-22 for [phase 41](../plan/41-ui-importers.md).

- Name each crate for its source format. Rename the [Slint importer](0076-slint.md)
  to `syna-ui-slint` and keep `syna::slint`. Use `syna-ui-qtdesigner`,
  `syna-ui-gtkbuilder` and `syna-ui-qml`. Separate frontends let applications
  select parsers independently, including the two distinct Qt languages.
- Cover Glade's GTK 3 output and GTK 4 GtkBuilder XML. Select mappings by
  version so changes to packing and child relationships remain explicit.
- Keep Designer and GtkBuilder files editable upstream. Map object names to
  typed inputs and commands in Rust. Avoid proprietary XML and sidecar files.
  Also lower supported native QML bindings. Preserve source diagnostics and
  validate ports at the shared component registry.

Follow the Slint delivery model. Compare runtime and generated descriptions,
exercise keyed reload and keep parsers out of generated applications.
