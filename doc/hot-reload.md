# Enable hot reload in a Syna application

Start with an application that implements [`syna::host::Application`](../crates/syna-host/src/lib.rs) and runs through `syna::host::Window`. The Winit runner already drives this lifecycle. Plain ECS and declarative apps use the same hooks. A custom event loop must deliver viewport and presentation events, dispatch pending work on wake, draw requested frames and honor close requests.

| What you want | What the application supplies |
|---|---|
| Reload styles, catalogs or assets | Register the relevant paths with `Development` |
| Reload a declarative layout | Register the adapter's parser and reconciliation callback |
| Patch Rust and automatically restart for larger edits | Register one behavior module and two checkpoint callbacks |

Syna owns file watching, worker compilation, patch dispatch, diagnostics and the restart process. Your app owns the meaning of its state. You can use resource reload alone.

## 1. Enable development features

In the application package's `Cargo.toml`, add a feature for the workflow you want.

```toml
[features]
dev = ["syna/patch"]
```

`syna/patch` includes `syna/reload`. Use just `syna/reload` for resource-only sessions. Include any features needed to run your app, such as `desktop`, because the launcher disables default features. For Winit inspector integration, also enable `syna-host-winit/live-inspector` and `syna-host-winit/reload` and configure the inspector in your runner. The inspector is optional.

## 2. Register the window

Add this method to your existing `impl Application for App`. The example assumes `self.root` is an `Entity` and `self.ui` is a `Ui`. Use the entity inside a handle if necessary, for example `self.root.0`.

```rust
#[cfg(feature = "dev")]
fn development(&self) -> Option<syna::host::Development<Self>> {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dev = syna::host::Development::new(self.root, |app: &mut Self| &mut app.ui);
    dev.styles(source.join("app.scss"));
    dev.rust(source.join("policy.rs"), policy::behavior::PATCH, Self::save, Self::restore);
    Some(dev)
}
```

Omit `dev.styles(...)` if you have no stylesheet. For resource-only sessions, omit `dev.rust(...)` and skip to step 4. Register only files your app uses. See [chat resources](../examples/list-window/src/chat/application.rs) and [declarative layout reconciliation](../examples/markdown-window-syna/src/reader/reload.rs).

## 3. Supply Rust behavior and restart state

Declare `mod policy;` in `src/main.rs`. Put the following in `src/policy.rs` and call `policy::behavior::increment(self.count)` from your command handler to update a `u32` counter.

```rust
#[cfg_attr(feature = "dev", syna::patchable)]
pub mod behavior {
    pub fn increment(count: u32) -> u32 {
        count + 1
    }
}
```

Keep one public inline module in this file. The attribute generates `PATCH` in development builds. Each function can take up to two `u32`, `u64` or `usize` arguments and return one such value. Simple arithmetic and conditionals can patch in place. Calls, macros, signature changes and other watched Rust files trigger a Cargo rebuild.

Add the checkpoint methods to your application. This example saves a version and a count. Add `serde_json = { version = "1", optional = true }` under `[dependencies]` and include `"dep:serde_json"` in `dev` for this example. Syna accepts any byte format.

```rust
#[cfg(feature = "dev")]
impl App {
    fn save(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&(1u8, self.count)).map_err(|error| error.to_string())
    }

    fn restore(&mut self, data: &[u8]) -> Result<(), String> {
        let (version, count): (u8, u32) =
            serde_json::from_slice(data).map_err(|error| error.to_string())?;
        if version != 1 {
            return Err("Unsupported counter checkpoint".into());
        }
        self.count = count;
        Ok(())
    }
}
```

Restore after the first viewport. Update your signals or widgets if they cache the restored value. For larger models, follow the versioned Serde examples for [Markdown](../examples/markdown-common/checks/development/checkpoint.rs) and [chat](../examples/list-window/src/chat/checkpoint.rs). Validate before mutating live state. Save logical keys and user data. Recreate ECS entities and native handles in the new process.

## 4. Run and verify

Run `just dev my-app` from the workspace root with your package name. The package and binary must have the same name. The recipe forwards trailing arguments. For example, try `just dev list-window --inspect`. Use trusted source only. Saving Rust files can execute new code automatically.

1. Change `count + 1` to `count + 2`. The next click should use the new increment in the same window.
2. Introduce a compile error in `src/main.rs`. The current window should keep working. Change the count while the error is present.
3. Fix the error and leave a valid source change. After a successful build, Syna checkpoints the latest count, closes the window and relaunches with the original arguments. Verify the count survives.

The Rust watcher follows existing workspace Rust inputs from Cargo dep-info and their manifests. A new unreferenced file alone will not trigger a build. Launch through `just dev` to start the supervisor. Enabling the Cargo feature alone only compiles support.

If restore fails, close the app and check the terminal for the retained checkpoint. Retry with `SYNA_RESTORE=/path/to/state.json just dev my-app`. Treat checkpoints as sensitive plaintext. Syna removes its temporary checkpoint after successful restoration and presentation.

See [implementation limits and verification](agentic/plan/34.2-rust-patches.md) and [the shared host API](../crates/syna-host/src/development.rs).
