# Yaru for Syna

Use the Ubuntu font and Yaru colors with any Syna UI. The workspace dependency
disables default features. Outside this workspace, set `default-features = false`
for theme-only use.

## Apply styling

Install the theme before mounting controls. Supply a fallback font for glyphs
missing from Ubuntu Regular. The [PDF reader](../../examples/pdf-window/src/reader.rs)
uses the same setup for declarative controls.

```rust
use syna::style::Style;
use syna_yaru::Resources;

let resources = Resources::installed();
let colors = resources.install_theme(&mut ui, dejavu::sans::regular().into());
ui.world.set_theme(Style::SHEET, Some(syna_yaru::toolbar(colors))).unwrap();
```

The optional toolbar sheet styles ordinary Syna buttons. Use
`class="suggested-action"` or `class="destructive-action"` for emphasis.
Set `Style::SCOPE` on a container to limit the sheet to its subtree.

`Resources::installed()` looks in XDG, Snap and system data directories.
`Resources::from_roots` accepts an ordered list of data directories.
`Resources::default()` skips discovery for deterministic replay. The fallback
includes light colors and [Ubuntu Regular](assets/README.md). GTK color
overrides support six-digit hex definitions. For Yaru GTK 3 and 4 resource
imports, install the GLib `gresource` utility to read the adjacent
`gtk.gresource` bundle. Set `SYNA_TRACE_YARU=1` to print resource paths.

## Symbolic SVG buttons

Enable `syna-yaru/svg` and install the resolver before mounting the UI.
The resolver searches installed Yaru icons for `<name>-symbolic.svg`, then
tries your [bundled SVG bytes](../../examples/pdf-window/src/reader/icons.rs).
It uses the button foreground color and caches up to 2 MiB of rasterized icons.

```rust
ui.set_icon_resolver(resources.symbolic_icons(icons::fallback));
// On viewport changes
ui.set_icon_scale(host.viewport.scale);
```

```syna
button text="Next" icon="go-next" icon_only=true { on click => next() }
```

Omit `icon_only` to show the caption beside the icon. The caption supplies
the accessible name and appears if lookup fails. In Rust, use
`button.icon(&mut ui, "go-next", true)`. For custom resolvers, the facade's
`svg` feature exposes `syna::assets::decode_svg_icon(bytes, pixels)`.
Use self-contained SVG shapes with text converted to outlines.

## PNG icons

Enable the `icons` feature and retain the handle from `resources.icons()`.
`icons.lookup("document-open")` returns an optional bitmap. The first lookup
decodes a PNG under `icons/Yaru/<size>/<category>` and caches it for all
clones of that handle. PNG lookup uses files on disk.

Use `resources.icons_with_fallback(lookup)` to provide application-owned PNG
bytes when an installed icon is missing or invalid. See the [App Center
icon bundle](../../examples/app-center/assets/icons/README.md) and its
[build script](../../examples/app-center/build.rs). The `get` convenience
method returns a transparent pixel for a missing icon.

The `flutters` feature enables the Flutter-style controls and includes
`icons`. It remains enabled by default for standalone crate users.
