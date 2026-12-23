# syna-mermaid

Draw a [Pele](../pele-rs/README.md) model into a dedicated Syna scene.
The same drawing can be exported as SVG. Native rendering uses vector paths
and the host's Syna text engine.

```rust
use syna_mermaid::{Sheet, pele, snapshot};
use syna_scene::Scene;
use syna_text::Text;

fn diagram(text: &mut Text) -> Scene {
    let model = pele::parse("pie\n'Cached': 3\n'New': 1").unwrap();
    let drawing = model.drawing();
    let style = Sheet::from_css(".pele { --pele-series-1: #168165; }").unwrap();
    let mut scene = Scene::default();
    scene.apply(&snapshot(&drawing, text, &style, 1)).unwrap();
    scene
}
```

Keep the drawing when changing colors. Supply an increasing epoch when
replacing the same scene. A snapshot replaces all scene content. Pass the
scene to Syna's CPU or GPU renderer at the desired display scale.

`Sheet::from_css` supports single-class selectors such as `.pele`,
`.pele-pie` and `.pele-slice`. It handles color variables, fill, stroke,
font size and corner radius. Font size changes reshape text inside the
existing boxes. SVG export uses the drawing's default CSS variables and
classes independently of the native sheet.

## Embed in a UI

Use `Embedded::new(model.drawing())` for a diagram inside an existing
scene. Give it a dedicated container and install fonts in the UI first.
Measure with `diagram.height(width, zoom)` and allocate that height at the
same content width. Call `diagram.update(ui, container, width, zoom, &sheet)`
with a retained `Arc<Sheet>`. The diagram scales down to fit, centers
horizontally and owns the container's children. Replace the sheet to
restyle it. Supply the accessible name and description in the host component.

The [Markdown view](../syna-markdown-view/src/diagrams.rs) uses this path.
Try the [shared reader sample](../../examples/markdown-common/sample.md)
under **Exposure notes**. In reading mode, fences tagged `mermaid` render
as diagrams. Editing exposes the source. Invalid diagrams stay readable
as code. Use `accTitle` and `accDescr` to describe a diagram to screen readers.

## Checks

```sh
cargo test -p syna-mermaid
PELE_DIR="$HOME/Projects/pele" cargo test -p syna-mermaid upstream_native -- --ignored
cargo test -p syna-mermaid fractional_gpu -- --ignored
```

The last check requires a compatible wgpu device. See the [batch results](../../doc/agentic/plan/pele.md)
for coverage and known differences.
