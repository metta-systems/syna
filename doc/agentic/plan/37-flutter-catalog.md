# Phase 37 — Flutter authoring and App Center

Planned under [ADR 0039](../adr/0039-flutter-adapter.md), [independent layout](../adr/0029-independent-layouts.md) and [phase order](../adr/0075-follow-up-order.md). [ADR 0078](../adr/0078-flutter-crates.md) assigns widget behavior to `syna-flutters`, Ubuntu controls to `syna-yaru` and portable providers to `syna-providers`.

## Compatibility target

[ADR 0077](../adr/0077-flutter-target.md) sets Flutter as the target. Design an idiomatic Rust API that lets Flutter developers recognize widget composition, build context, state ownership, keys, layout and provider watches. Draw on `~/Projects/butterfly` for concise Rust expressions such as `row!`, `column!` and chained modifiers. Builds and tests must work without that checkout.

Port [Ubuntu App Center](https://github.com/ubuntu/app-center/tree/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib) into one `examples/app-center` package. Compare the Rust implementation with upstream Dart for structure and interaction, and with the [Store captures](https://snapcraft.io/snap-store) for appearance. Preserve upstream widget boundaries, navigation and provider responsibilities where practical. Record every workaround that forces a Flutter developer to restructure a screen or reach into the ECS.

## 37.0 — Replace the constraint API

[ADR 0079](../adr/0079-layout-constraints.md) replaces the width callback with [Constraints](../../../crates/syna-layout/src/lib.rs) before widget work. The Flutter adapter can alias this type later.

### Migrating a layout

- Accept `constraints: Constraints` and `measure: &mut dyn FnMut(usize, Constraints) -> Measurement`. Pass `Constraints::tight(slot.size)` for an allocation, `Constraints::loose(maximum)` for a size cap and `Constraints::default()` for an unbounded query.
- Deflate padding before measuring. Use `bounds.loosen().tighten(Some(width), None)` for a known width with a loose height. Test `has_bounded_width()` and `has_bounded_height()` before fixing an axis to its maximum. Constrain the reported size.
- Flex probes the natural main extent and applies allocated lengths. Loose bounds let controls shrink-wrap. Stack handles stretch independently per axis. Absolute uses explicit dimensions or opposing edges. Grid supplies known row heights during column measurement and resolves wrapped rows at their column width.
- The [driver](../../../crates/syna-core/src/layout.rs) caches preferred measurements by both minima and maxima. A height-only change can reuse a paragraph at the same wrapping width. The inspector records both ranges.

### Regression checks

The [thumbnail test](../../../crates/syna-layout-flex/tests/constraints.rs) exercises the production driver. In a 300-wide row with a 120 × 60 proportional thumbnail, heights 60 → 30 → 60 now place the sibling at 120 → 60 → 120. The old positions were 120 → 120 → 120. Additional checks cover unbounded nested flex, cache reuse, padding, loose controls, grid spans, absolute edges, stack alignment and paragraph reuse.

### Measurements

On the Apple silicon macOS host, run `just profile-resize` in release mode. One baseline run preceded the API change. Two repeat runs followed it. Each trace uses 100 measured samples after warmup. These CPU timings exclude GPU completion and display cadence.

| Trace | Before | After, two runs |
|---|---:|---:|
| 128 paragraphs, isolated height layout p50 | 8.67 µs | 9.42 / 10.54 µs |
| 128 paragraphs, isolated width layout p50 | 18.83 µs | 19.04 / 18.79 µs |
| ECS reader, 100k drag p99 | 0.236 ms | 0.255 / 0.221 ms |
| Syna reader, 100k drag p99 | 0.335 ms | 0.338 / 0.329 ms |
| ECS reader, 65,540-byte block p99 | 2.53 ms | 2.78 / 2.59 ms |
| Syna reader, 65,540-byte block p99 | 3.83 ms | 4.17 / 3.98 ms |

The height-only layout median increased by 0.75–1.87 µs. Both repeat runs kept the same maximum text layout counts and zero anchor drift in the 100k drag. Neither repeat exceeded 8.33 ms. A separate run during a concurrent workspace build missed the budget 16 times on the Syna long block. Keep build contention separate from the isolated measurements.

The preferred-cache probe saw one hit for three requests with identical maxima and alternating height minima. The [text test](../../../examples/declarative/src/tests/responsive.rs) observed no extra shaping or line layouts across four height changes. `just markdown-compare` matched all 15 captures and the command trace for generated and runtime Syna and Slint against ECS.

## 37.1 — Widget proof and first App Center flow

[ADR 0080](../adr/0080-flutter-authoring.md) sets the widget, callback and provider APIs.

### Running the first port

Run `cargo run -p app-center` and type `fir` in Search. Use Tab and Enter to open Firefox. Add `-- --fail-once` to exercise Retry or `-- --smoke` for an automatic native replay. The mock waits 300 ms per request and 15 ms in smoke mode. The [screen code](../../../examples/app-center/src/screens.rs) has no direct World access. The [host entry](../../../examples/app-center/src/main.rs) supplies resources, the mock catalog and timing.

### Authoring comparison

| Ubuntu Dart | Rust port and differences |
| --- | --- |
| [ExplorePage](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/explore/explore_page.dart) builds a responsive scrolling shell | `ExplorePage` implements `ConsumerWidget`. A column holds `SearchRow` and one keyed `YaruCard`. `AppCard` uses an expanded column beside an explicit Details button. Scrolling sections and tapping the entire tile remain open. |
| [SearchPage](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/search/search_page.dart) watches query-dependent results | The field updates `query()`. A derived `search()` watches it and `catalog()`. Explore displays results inline. Search has no separate route or sort menu yet. |
| [UnifiedAppPage](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/apps/unified_app_page.dart) watches details by entry and invalidates on retry | `reference.watch(app_details(id))` returns `AsyncValue`. Retry invalidates that key. The selected ID switches pages. Back remounts Explore from the saved query and restores focus by key. A general route stack and offstage state remain open. |

### Verification and limits

- [Widget tests](../../../crates/syna-flutters/tests/tree.rs) retained focus, selected text and state over 20 keyed reorders. Four descriptions shared a stable entity count. Same-key type replacement disposed the counter once and rejected an old action. Sixteen consumer rebuilds retained one watch, then released its graph edges.
- Wrapped label slots matched plain ECS at 260 and 720 logical pixels with 1× and 1.5× type. The [shared flex algorithm](../../../crates/syna-layout-flex/src/lib.rs) uses natural size on an unbounded axis and finite overflow for fixed children. The adapter exposes this policy. Flutter-specific flex diagnostics and sliver behavior remain unverified.
- [Provider tests](../../../crates/syna-providers/tests/scope.rs) cover separate family members, scope identity, late completion and disposal. Derived reads collect transitive revision signals in one World computation per watcher. The initial implementation rebuilt the root descriptions on a change and kept all entries until scope disposal. [Phase 38](38-providers.md#results) added memoization, selective rebuilds and family eviction.
- The portable host test checked CPU output, accessible labels, keyboard search, loading, failure, retry, data and return focus. A localized empty search verified a translated field name and status. `just l10n` regenerates the source template and keys. The macOS replay passed with synthetic key events after presentation. It requires a visible, focused window. Native speech and human input remain unverified.
- Run `cargo test -p syna-flutters --no-default-features` to exercise widgets independently of providers. No new external dependencies were introduced. This small flow supplies no large-tree performance or 120 Hz claim.

## 37.2 — Ubuntu screen fidelity

| Reference | Exercise |
|---|---|
| [Explore](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-38-37-1776162908.png) | Rail, search, featured banner, icons, ratings, responsive cards, mixed scrolling sections and lazy grids |
| [Details](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-39-45-1776162908.png) | Back navigation, publisher, install state, channel selection, metadata, screenshot gallery |
| [Manage](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-42-56-1776162908.png) | Updates, installed search, format filters, sort, system toggle and row actions |

### Route inventory at the start of 37.2

The pinned [StoreRoutes](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/store/store_routes.dart) declares eleven paths. The initial [Store](../../../examples/app-center/src/screens.rs) switches on a selected ID. It only renders a partial Explore, inline search and one details page.

| Upstream paths | Planned coverage |
| --- | --- |
| `/explore`, `/search` | Separate search and category results from Explore. Restore query, category, sort, scroll and focus on return. |
| `/snap`, `/deb` | Share a details screen. Identify a package by source and ID even when display names coincide. Preserve the originating page. |
| `/manage` | Add updates and installed packages, filters, sorting and actions. Open Details from Manage. |
| `/local-deb`, `/externalTools`, `/addons`, `/additionalDrivers`, `/mediaSupport`, `/gstreamer` | Unported. Record them separately from the five paths above. Linux services remain deferred. |

### Implementation order under [ADR 0081](../adr/0081-flutter-viewport.md)

1. Settle scrolling, route lifetime and visual resources. Start with one vertical viewport containing a banner, a heading, a responsive grid and a list. Reuse [keyed measurement](../../../crates/syna-widgets/src/list.rs) and [list semantics](../adr/0022-accessible-list.md). Verify that the adapter disposes watches and state when rows leave the mounted range. Resize across column counts and retain the first visible package by key.
2. Build the persistent shell and reusable Yaru controls. Match Explore and [Search](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/search/search_page.dart). Exercise whole-card activation by pointer, keyboard and accessibility. Confirm that a late response cannot replace results for a newer query.
3. Build Details with a horizontal gallery inside the vertical page. Route wheel input by axis. Check focus restoration after Back, including an originating card that must first be scrolled into view. Test channel changes, install progress, cancellation, failure and retry against in-memory providers.
4. Build Manage over the same package state. Check that install and removal propagate across pages. Exercise an empty update list, disabled actions, filtering, sorting and same-name packages from different sources. Define a focus fallback when removal eliminates the originating row.
5. Replay each path on the portable host and smoke-test the native window. Capture all three screens at the reference size (1384 × 904 including exterior margins) and at a narrow width. Compare client bounds separately from desktop decorations. Record typography, spacing, color, imagery, accessible roles, names, collection counts, keyboard order and unresolved differences.

**Check** Repeat Explore → Search → Details → Back and Manage → Details → Back. Verify the correct destination, selected package, query, scroll anchor and focus. Track live entities and watches while increasing the catalog size at fixed viewport dimensions. Keep reusable behavior in the toolkit and adapter crates under [ADR 0078](../adr/0078-flutter-crates.md).

### 37.2 results and limits

Flutter syntax describes Syna entities. The adapter reconciles keys and keeps page descriptions.
Syna owns layout, focus scopes, accessibility, provider subscriptions and motion timing.
A pushed page covers the previous page immediately for input and accessibility. Paint overlaps
for 180 ms unless motion is reduced. Pop disposes the outgoing page after its animation.
A row leaving the mounted range loses its local state and watches. Keep durable data in providers.

- At 440 × 240, mixed sections with 1,000, 10,000 and 100,000 items each mounted 10 entities
  and 8 watches. The shared viewport indexes runs of equal-height rows. Variable heights
  within a run and automatic viewport sizing remain gaps. These counts exclude catalog storage.
- At 1100 × 580, scrolled Explore held 135 entities, Details raised that to 215 and Back
  returned to 135. Returning after a resize to 500 × 430 reveals the focused card in the
  new column layout. If its owner disappears, focus traversal falls back to the first target.
- Portable checks cover pointer and accessibility activation, stale requests, query races,
  gallery scrolling, channel changes, cancellation, retry, updates, removal and Snap/Deb
  identity. The macOS replay exercises keyboard search, failure, retry and Back.
  Cards expose named buttons with collection positions. Rail controls precede Search in
  traversal. Native screen reader order and offscreen navigation still need review.

To reproduce the six CPU captures from the workspace root, run

```sh
mkdir -p target/app-center
SYNA_CAPTURE="$PWD/target/app-center" cargo test -p app-center checks::screens
```

Compare the 1330 × 850 client area with the reference images above and the compact
500 × 620 layout. Explore uses a 210 px rail and an 850 px content column at reference
width. The banner starts about 24 px higher. The rail collapses to icons at narrow widths.
Details places the gallery higher and only LibreOffice has real screenshots. Manage uses
cycling controls for filters. Search shares the shell and uses inline results. The six other
paths in the inventory remain open. Typography, brand imagery and spacing still differ.

[syna-yaru](../../../crates/syna-yaru/src/resources.rs) searches XDG data roots, Snap mounts
and system paths. App Center supplies its own [offline icons](../../../examples/app-center/assets/icons/README.md).
The [resource guide](../../../crates/syna-yaru/README.md) covers theme-only use and icon lookup.
On Ubuntu expose dependencies through `XDG_DATA_DIRS` or the snap's `data-dir`, `usr/share`
or `gnome-platform/usr/share`. Color lookup handles direct six-digit hex GTK
`@define-color` values only. Imported styles, GResources and symbolic SVG rendering
still require integration. Resource fallback was tested with fixtures. Verify the actual
Ubuntu theme, fonts and packaging on Linux.

## Provider integration with phase 38

Keep providers usable outside Flutter. Offer a default integration through the adapter. Start with the smallest real scoped read, watch, derived value and override path needed by App Center. Expand lifecycle, invalidation and isolation tests in phase 38. Avoid a temporary second reactive graph.

Use in-memory package providers exclusively on macOS. Cover loading, empty, partial source failure, late search responses, retry, same-name Snap and Deb entries, changed plans, cancellation, progress, failure and success. Confirm that mock changes propagate across pages. Defer snapd, PackageKit, AppStream and authorization to Linux integration.

## 37.3 — Cross-adapter checks and gap report

[ADR 0082](../adr/0082-flutter-native-components.md) records the approved component,
layout and presentation state choices. Run `cargo run -p markdown-window-flutter` or
`just dev markdown-window-flutter --inspect`. Compare the [StatefulWidget](../../../examples/markdown-window-flutter/src/reader/screen.rs)
and [activation routing](../../../examples/markdown-window-flutter/src/reader/navigation.rs)
with the [imperative reader](../../../examples/markdown-window-ecs/src/reader.rs),
[Syna markup](../../../examples/markdown-window-syna/src/reader.syna) and
[Slint source](../../../examples/markdown-window-slint/src/reader.slint).

### Capability review

| Exercise | Classification | Evidence or counterexample |
|---|---|---|
| App Center nested rows and cards | Already supported | Compare wrapping and allocated slots with ECS in [tree tests](../../../crates/syna-flutters/tests/tree.rs). |
| App Center retained routes and watched filters | Adapter work | [App replays](../../../examples/app-center/src/checks.rs) cover Back after a column change, stale actions and late results. |
| App Center mixed sections and active page semantics | Shared Syna change | The [viewport](../../../crates/syna-widgets/src/list/viewport.rs) indexes uniform runs. Scoped accessibility excludes covered pages. |
| App Center variable-height grid rows | Unresolved | Two rows in one run cannot request different heights. The run has a single extent. |
| Markdown editing and Find | Already supported in Syna | The [reference replay](../../../examples/markdown-common/comparison.kdl) transfers focus to Find and back, edits Unicode source, pastes and undoes. |
| Markdown document lifetime | Adapter work | [Component](../../../crates/syna-flutters/src/native.rs) registers native owners with Tree services. A changed placement retains the Find draft. Removal runs teardown before the parent disappears. |
| Markdown grid and overlays | Adapter work | Layout accepts the existing grid, stack, absolute and flex algorithms. Positioning changes write attached properties without adding wrapper entities. |
| Markdown RTL and accessibility | Already supported | The 560 and 520 px captures at 1.5× and the [keyboard trace](../../../examples/markdown-common/keyboard.kdl) matched ECS. Native speech remains unverified. |
| Markdown responsive embedding | Unresolved | Place two readers in a split window. The application still computes the document viewport from the window and reserved footer. See [layout counterexamples](../../flutter-layouts.md). |

The reader still reaches into Syna for focus targets, theme tokens, presentation geometry,
animated outline labels and accessible actions. It routes editing commands through native
capabilities. Its widget inputs include the visible heading titles, window size, word count,
mode and Find state. The tree skips reconciliation when these inputs and the catalog are
unchanged. Resource reload and checkpoint restoration have regression tests. Editing Rust
composition itself can require a rebuild. No independent Flutter runtime is involved.

### Verification

`just markdown-compare` passed with the original comparator for Flutter, runtime and
generated Syna, and runtime and generated Slint. Each matched ECS across 15 captures
and a 16-command trace. The check covers pixels, normalized accessibility trees, source,
selection and scroll anchors. The keyboard replay ran twice per mode. The macOS smoke
test presented frames before and after a resize and Japanese IME commit.

The shared inspector fixture previously expected a single newline to remove the paragraph.
ECS and Flutter both retained the same label. The [updated test](../../../examples/markdown-common/checks/replay.rs)
checks retention after one newline and removal after a blank line. All four readers passed
with inspection enabled. Run `cargo test -p markdown-window-flutter --all-features`
for the reader suite. The workspace passed 482 tests.

Passing this screen suite establishes compatibility for the exercised cases only. The
[layout inventory](../../flutter-layouts.md) records missing behavior such as local
constraint-driven construction, wrapping and sticky headers. The six remaining App Center
routes, Ubuntu resource checks and provider scenarios remain open as described above.

### Reader measurements

On macOS, `just profile-adapters` ran 31 release samples per reader in separate test
processes. Times below are p50 / p95 in milliseconds through scene extraction.
The first frame includes construction at 800 × 440. Resize crosses the outline and
compact footer breakpoints at 520 × 440. Palette toggles colors at that size.
These results exclude process launch, rasterization, GPU completion and presentation.

| Reader | First frame | Resize | Palette | Binary bytes | Peak RSS bytes |
|---|---:|---:|---:|---:|---:|
| ECS | 1.223 / 2.128 | 0.349 / 0.398 | 0.134 / 0.163 | 15,892,752 | 33,341,440 |
| Flutter | 1.259 / 2.031 | 0.376 / 0.425 | 0.139 / 0.168 | 16,284,320 | 30,670,848 |
| Syna generated | 1.654 / 2.984 | 0.519 / 0.664 | 0.149 / 0.208 | 16,908,512 | 31,670,272 |
| Slint generated | 1.641 / 2.219 | 0.589 / 0.662 | 0.149 / 0.167 | 16,909,984 | 33,325,056 |

Binary sizes use `wc -c` on the release headless executables left by
`just markdown-compare`. Peak RSS comes from one `/usr/bin/time -l` run per executable
with `--headless examples/markdown-common/keyboard.kdl target/keyboard-rss`. This includes
the replay harness and capture buffers. Small differences in peak memory or timing
should be remeasured before drawing conclusions.

## Widget construction

Compare the category tile in [ExplorePage](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/explore/explore_page.dart) with the Rust call site below. The Dart row wraps an icon, a fixed gap and an expanded one-line localized label. The enclosing tap target and semantics remain separate widgets.

```rust
row![
    Icon::new(category.icon(true)),
    SizedBox::width(8.0),
    Expanded::new(
        Text::new(category.localize(context))
            .max_lines(1)
            .overflow(TextOverflow::Ellipsis),
    ),
]
.main_axis_size(MainAxisSize::Min)
```

Use `row!` and `column!` as shorthand for typed builders under [ADR 0078](../adr/0078-flutter-crates.md). Verify ordinary application widgets can participate without editing a central widget enum. Check the [search sort menu](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/search/search_page.dart) for a watched selection and a deferred change callback that does not retain a borrowed build context.
