# 0067 — Development-only reload infrastructure

Accepted 2026-12-20 for [phase 34](../plan/34-live-reload.md), decisions 1A, 2B and 3D.

Keep shared reload infrastructure in `syna-reload`. Separate file watching and scheduling from each adapter's parsing, validation and reconciliation. Use [window messaging](0063-window-loopers.md) to return changes to the owning thread. Future adapters can reuse this path without depending on the Syna markup compiler.

Keep reload dependencies optional and disabled by default. A runtime switch alone would ship the watcher and patch infrastructure. Verify the production dependency graph and build without development features. Compile any Rust patch hooks out of the shipping path. Runtime markup loading remains an independent application choice.

## Reload scope and state ownership

- **2B, incremental.** Phase 34.0 covers markup, CSS, SCSS and Fluent. Phase 34.1 covers images and fonts. Phase 34.2 evaluates Rust patches independently of the Dioxus CLI. No phase requires `dx`. Keep the scheduling API independent of a patch compiler.
- **3D.** Match compatible siblings first. Move a compatible subtree across parents only for an unambiguous key. Retain the ECS entity, component instance and editor. Apply ordinary removals automatically. A component root can request a preservation warning or explicit protection through `Policy`. Accepting a reset applies only to the pending revision. Rejecting invalid markup or changing required reader exports never offers a destructive bypass.
- Expose `HotPatched` as a typed, observable ECS value on the window root and retain bounded history. Report rejection and protection as well as success so the inspector can explain what happened. Keep the existing ECS dependency mechanism and the owner-thread messenger.
- Preflight the candidate with the current output owners before disposing of the live program. Changing mounted output providers requires a restart in 34.0. Supporting replacement safely would require staging new provider lifetimes before commit.

## Shared development sessions, accepted 2026-12-20

[Phase 34.0.1](../plan/34.0.1-shared-development.md) moves session integration into the host. A dedicated bounded inbox shares the window wake callback. This preserves application message types. Chat and both readers use `syna-host-winit` for desktop presentation. Each window owns its watcher and drops it on close. Resource loaders stage complete candidates before an adapter reconciles its UI. Style and catalog installation follow successful reconciliation. Only declarative applications need a layout adapter. A package opts in through its `dev` feature. Require the package in `just dev <package> [args]` so the recipe needs no application-specific defaults.

## Phase 34.1 resources, accepted 2026-12-20

Use stable typed image and font handles with content revisions (1A). Keep portable storage in `syna-assets` (2A), independent of how bytes arrive. Future loaders can supply embedded binaries or resource files. The owning UI keeps image signals and an ordered font stack. Replacing a face keeps its slot. A prepared stack replaces the shaping engine as one unit. Render scenes retain immutable bytes through GPU completion and presentation release.

Use embedded defaults with editable development overrides (3A). Decode PNGs and validate font stacks on the reload worker. A missing or malformed input rejects the whole batch. Keep file watching and PNG decoding out of shipping builds.

## Phase 34.2 Rust patches

Use direct rustc cdylib compilation (1A), annotated inline modules (2A) and generation-owned libraries (3A). Keep the implementation and its private attribute macro under `syna-patch`. Normal builds use ordinary Rust calls. The existing `just dev <package> [args]` session compiles trusted local source automatically. Keep the compiler, supervisor and loader out of shipping dependency graphs. Restrict the first bridge to scalar values. Never pass ECS references, native handles, ownership or callbacks across it.

Keep the world live for compatible changes. For incompatible changes build a replacement before checkpointing application-owned state. Use versioned serialization, refuse unsupported versions and keep a recoverable checkpoint if restoration fails. A restart can reconstruct a new world, never reinterpret old memory. Keep resource and Rust watchers separate.

The development supervisor launches a private copy of the binary so Cargo can replace the build artifact while the window runs. Rebuilds happen on the watch worker. After success, the owner serializes the latest state, publishes the restart marker and closes. Relaunch with the original arguments. Restore after the first viewport and remove the checkpoint only after presentation. No additional recipe or confirmation key is required. Failed builds leave the old instance active.

Use one registered module per window in this experiment. Restrict hot code to simple scalar expressions because threads, delayed callbacks and thread-local destructors could outlive a loaded library. Dispatch through stable wrappers, lease the current generation for each call and release the library before its temporary files. Unsupported bodies and changed interfaces go through Cargo.
