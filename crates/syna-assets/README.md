# Image sources

Enable the optional `svg` feature on `syna` or `syna-assets` to import static,
self-contained SVG. The regular image path keeps vector geometry through
resize and display scale changes. For small fixed-size button artwork,
continue to use `decode_svg_icon` and the existing bitmap cache.

## Bind an image

```rust
use syna::{Ui, assets::decode_svg, core::Entity};

fn mount(ui: &mut Ui, owner: Entity, bytes: &[u8]) -> Result<(), String> {
    let source = decode_svg(bytes)?;
    let handle = ui.assets.image(&mut ui.world, "logo", source);
    handle.bind(&mut ui.world, owner).map_err(|error| format!("{error:?}"))
}
```

Register once and copy the handle to bind more instances. A name identifies
one live resource per window. Calling `image` again with that name returns the
existing handle. Call `handle.replace(&mut ui.world, decode_svg(bytes)?)` to
publish a new revision. Invalid input leaves the last good revision in place.
Development builds with reload and SVG enabled can watch the file through
`Development::image`.

Use `PaintStyle::IMAGE` to set a source directly. The image leaf reports its
natural size and centers the vector inside the allocated bounds, preserving
aspect ratio. For another fit policy, wrap the source in a fitted layout.
For a widget container use `container.image_source(ui, Some(source))` or
pass `None` to clear it. An A2UI host can register the source with
`catalog.image("brand", source)`. The wire message names the registered key.
Flutter callers can use `Image::source(source)` or
`Image::fitted(source, BoxFit::Cover)`. Clone the source to share geometry.

## Bitmap migration

`Assets::image`, `Image::replace` and Flutter's `Image::fitted` still accept
bitmaps. Read the current `ImageSource` through `handle.source(&world)`.
`handle.bitmap(&world)` now returns `Option<&Bitmap>`. Bound handles write
`PaintStyle::IMAGE`, which takes precedence over the older stretched
background property `PaintStyle::BITMAP`.

## Import limits

- UTF-8 XML up to 1 MiB, 16,384 XML nodes and 64 levels of nesting.
- Up to 131,072 commands, 64 active layers and 1,024 stops per gradient.
- Paths, basic shapes, fill rules, strokes including dashes, linear and
  radial gradients, transforms, group opacity and single-shape clip paths.
  Multiple groups can nest clips.
- Text, images, scripts, stylesheet elements, use references, patterns,
  filters, masks and compound clip paths are outside the subset. Convert
  text and reused symbols to paths. External assets are never loaded.
  The importer uses usvg normalization and is not a general SVG validator.

Run `cargo run --release -p syna --example image --features svg` for a
headless comparison. See the [phase checks](../../doc/agentic/plan/46-svg-images.md).
