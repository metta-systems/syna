# syna-a2ui

Embed an agent-controlled form or results panel in a Syna application. The
producer sends [A2UI 1.0 messages](https://a2ui.org/specification/v1.0-a2ui/).
The host owns the window, transport, permissions and native components. The
adapter validates data, resolves bindings and reconciles ordinary Syna widgets
under a host-owned container. No Rust, markup or scripts arrive over the wire.

## Try it

Run `cargo run -p a2ui-search`. Search for **audio** and select Wave Studio.
The local producer sends the first result immediately, then adds more results
and sorts them. Selection requests a local details action. Compare the
[form messages](../../examples/a2ui-search/ui/search.json) with the
[host and producer](../../examples/common/a2ui_search.rs).
No service, network or model credentials are required.

## Author the same form in Syna markup

Run `cargo run -p a2ui-search-syna`. Its [search.syna](../../examples/a2ui-search-syna/ui/search.syna)
uses the Syna parser with Basic Catalog component names. The trusted producer
passes a parsed document and initial data to [markup::create_surface](src/markup.rs).
Both examples then send the same A2UI messages through the same host and renderer.

- Give each component a unique `key` and the top component `key="root"`.
- Bind `model.query` to `/query`. Inside `for app in model.results key=app.id`,
  `app.name` resolves relative to the current row. A loop supplies one template.
- Pair `required=model.query` with a `message` to generate a required check.
- Use `on event => search(model.query)` for a producer event and
  `on function => details(app.id)` for a local action. The final field name
  becomes the argument key. The host still registers both signatures.

This producer supports the markup subset used by the search example. Keep
sending JSON over the wire. The renderer never executes incoming markup.

## Embed a surface

Add `syna-a2ui` and `syna` to an application with a text engine installed.
Allocate one container per allowed surface. Keep the surface alive between frames.

```rust
use syna::{Container, Ui};
use syna_a2ui::{Catalog, Surface, Type};

fn search(ui: &mut Ui, parent: Container, initial: &str) -> Result<Surface, String> {
    let mut catalog = Catalog::default();
    catalog.event("search", &[("query", Type::Text)]);
    catalog.function("details", &[("id", Type::Text)]);
    let mut surface = Surface::new(parent, catalog);
    surface.receive(ui, initial)?;
    Ok(surface)
}
```

1. Route one JSON envelope at a time to `receive`. Start with `createSurface`.
   Use `updateComponents` to replace whole definitions by ID and
   `updateDataModel` to write a JSON pointer. A null value deletes a key.
   Definitions can arrive before their parent. Rendering begins at `root`.
2. Route a portable host event once using `surface.event(ui, event, host)`.
   Forward `Dispatch::Producer` to the authorized producer. Match
   `Dispatch::Local { name, args }` in the host and check application permissions
   before performing the operation. Neither registration grants access to the
   World. Only explicitly named text, number and boolean arguments are accepted.
3. For a single surface call `surface.update_frame`. For multiple surfaces call
   `screen_mut().update` on each with the shared animation frame, then call
   each surface's `after_layout` inside one `Ui::update_frame_with_layout`.
   Include `screen().providers(ui)` in accessibility extraction.
4. Deliver `deleteSurface` or call `surface.clear(ui)` before discarding a slot.
   This releases mounted entities, subscriptions, routes and local state.

## Native components

The adapter uses the [shared mount path](../syna-declarative/src/mount.rs),
[control compositions](../syna-declarative/src/controls.rs) and
[widget behavior](../syna-widgets/src/form.rs). To expose a trusted custom
leaf, implement `syna_declarative::Component`, register it with
`catalog.component::<Badge>("local", "Badge")?` and supply
`"@catalogId": "local"` on that component. Scalar inputs come from its
native descriptor. The [integration tests](tests/surface.rs) include an example.

| Basic component | First implementation |
|---|---|
| Text, Icon, Image | Plain labels with heading sizes, fallback glyphs and exact host bitmap keys registered through `catalog.image`. No URL loading. |
| Row, Column, List | Flex alignment and weight, explicit children or scoped templates. Lists retain bounded children and scroll on either axis. String item IDs preserve identity across reorders. Other items use their index. |
| Card, Tabs, Divider | Themed containers, local page selection and horizontal or vertical rules. Only the active page mounts. |
| Button, TextField | Text or icon captions, button checks, single and multiline editing, two-way model paths, IME and accessibility routing. |
| CheckBox, ChoicePicker, Slider | Toggle and selection buttons, local filtering, a draggable range and stepped controls. |
| DateTimeInput | A [reusable picker](../syna-widget-datetime/src/lib.rs) with bounded day, hour and minute steps. Combined values use UTC. |

## Scope and limits

This is a partial [Basic Catalog](https://a2ui.org/specification/v1.0-basic-catalog-implementation-guide/)
implementation. Video, AudioPlayer, media URL handling and Modal are excluded.
The adapter accepts 1 MiB messages and retained JSON state per slot, at
most 2,048 definitions, a bounded expanded tree and 48 reference levels.
The host limits concurrent slots and controls session authentication.

Bindings support absolute and item-relative paths, `@index`, validation,
boolean checks, path interpolation and basic number, currency, date and
plural formatting. Formatting currently uses English conventions.
`openUrl` requires explicit local registration and host policy. No automatic
model export, function RPC or remote catalog fetching is implemented.

The [phase record](../../doc/agentic/plan/39-a2ui.md#results-and-limits)
tracks remaining compatibility and performance work. Run
`cargo test -p syna-a2ui -p syna-widget-datetime -p a2ui-search -p a2ui-search-syna` for focused checks.
