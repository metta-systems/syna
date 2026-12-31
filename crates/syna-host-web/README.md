# Syna browser host

Mount a portable `syna_host::Application` in a CSS-sized, focusable canvas.
The page owns the canvas, the surrounding content and the mount handle.
Use an explicit CSS width and height without padding, borders or transforms.
The host sizes the backing buffer using the display scale.

## Run the example

From the repository root, install the target and matching local packager once.
Repeat `cargo xtask web-tools` after cleaning `target/` or updating wasm-bindgen.

```sh
rustup target add wasm32-unknown-unknown
cargo xtask web-tools
cargo xtask web-build release
cargo xtask serve
```

Open [the counter](http://127.0.0.1:8080/) and [the browser checks](http://127.0.0.1:8080/check.html).
With Just, use `just web-tools` and `just web` for the same steps.
Use `cargo xtask serve 9000` or `just web 9000` for another port.
`just web` and its alias `just web-profile` use optimized WASM. The Markdown
reader renders on the browser thread and can be slow in debug builds.
Use `just web-dev` for faster compilation or `just web-build` to package
debug files without serving. All profiles share `target/web/`. Reload the
page after switching builds. Serve the whole directory, including the snippets and WASM file.

## Embed another application

Follow the [counter entry point](../../examples/host/web/counter.rs) and its
[cdylib target](../../examples/host/Cargo.toml). Export a function that calls
`syna_host_web::mount(canvas, app)`. Pass embedded fonts and portable resources.
After running wasm-bindgen with `--target web`, import the generated module.

```js
import init, { mount } from "./web_counter.js";
await init();
const canvas = document.querySelector("canvas");
const handle = mount(canvas);
canvas.addEventListener("syna-close", () => handle.free(), { once: true });
```

Keep the handle alive. When removing a live canvas yourself, call `handle.free()`
once before removal. This cancels frames, timers and listeners. An application
close request detaches the host and emits `syna-close` so the page can release
the handle and update its UI.

## Focus and editing

The host calls `Application::semantics` after UI updates. The
[`syna-a11y-web` adapter](../syna-a11y-web/src/lib.rs) projects the resulting
window into a sibling DOM tree. Give each canvas a parent that permits this
sibling. Use `div:focus-within + canvas` for a visible focus outline.
Native controls participate in page Tab order. The canvas gives up its Tab
stop when interactive semantic controls exist.

Publish the standard field subtree and route `Event::Access` to
`MountedField::accessible_request`. Forward preedit, commit and cancellation
to the focused editor and bind commands with `editor_key`. See the
[Notes example](../../examples/host/web/editor.rs). The browser proxy handles
plain-text copy, cut and paste during clipboard events. Portable commands
that access `HostContext::clipboard` directly still use mount-local memory.

## Typed page messages

Use `mount_with_messages::<_, Command, _>` to opt in. Define a deserializable
wire command and implement `From<Command>` for your application message.
The builder receives a typed `Sender<Reply>` for serializable replies.
See the [counter bridge](../../examples/host/web/counter.rs).

```js
canvas.addEventListener("syna-message", event => {
    console.log(event.detail.count);
});
handle.send({ type: "increment", amount: 5 });
```

Use JSON-compatible values. Invalid messages and full or closed queues throw
synchronously. Messages are processed on the portable dispatcher. Replies
are delivered as canvas CustomEvents in a microtask, allowing listeners to
reply or unmount. Pending notifications are dropped on teardown.

## Measure editing

Run `just web-profile` and open [the optimized replay](http://127.0.0.1:8080/profile.html).
Use [the call counter](http://127.0.0.1:8080/profile.html?count) separately to
avoid timing instrumented bindings. [The longer workload](http://127.0.0.1:8080/profile.html?long)
starts with 4 KiB of additional text. See [measurements and limitations](../../doc/agentic/plan/40-web.md#403-results).

## Run the application replays

`just web` and `just web-profile` package four independent modules. Open
[JSON search](http://127.0.0.1:8080/apps.html?a2ui_search),
[.syna search](http://127.0.0.1:8080/apps.html?a2ui_search_syna) or
[the ECS reader](http://127.0.0.1:8080/apps.html?markdown_window_ecs).
Both search descriptions use the local producer. The reader loads
`sample.md` from the same directory. To embed another document, pass its
source and the reduced-motion preference to the reader module's
`mount(canvas, source, reducedMotion)`. Fonts travel inside each WASM file.

The host forwards wheel deltas as portable scroll events. The embedding page
decides when to prevent page scrolling or browser shortcuts. The reader
[page](../../examples/host/web/apps.html) demonstrates this for Find, paging
and function keys. Ctrl-wheel remains available for browser zoom.

- [Replay all applications](http://127.0.0.1:8080/apps-check.html) checks the
  counter, streamed results, search pixel parity and reader interactions.
- Run `just web-reference` from the workspace before opening
  [the native comparison](http://127.0.0.1:8080/apps-check.html?reference).
  Regenerate the reference images when editing the reader or sample.
- Use `just web-profile` and [the resize workload](http://127.0.0.1:8080/apps-check.html?profile)
  for separate module loading, first canvas paint and steady frame timings.
  Keep the tab visible. See [Phase 40.4](../../doc/agentic/plan/40-web.md#404-results)
  for the workload and limits.

## Pointer samples

The canvas forwards pen and touch contact width and height in CSS pixels.
Browsers can supply default values for unsupported sensors. On a pointer
move with a nonempty `getCoalescedEvents()` list, the host delivers the
samples in order using their time relative to the parent event. An empty
list or missing API delivers the original move once. Rendering stays on
the canvas animation frame.
