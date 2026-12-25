# Phase 47 — App Center completion and Linux backend

[Roadmap](../implementation-plan.md) · [Phase 37.2 inventory](37-flutter-catalog.md#route-inventory-at-the-start-of-372) · [Provider lifecycle](../adr/0086-provider-scopes.md)

**Implementation completed 2026-12-27.** See the [verification results and limits](#phase-47-implementation-closeout).

The goal is a standalone application with full functional parity against
Ubuntu App Center on GitHub main. Validate every user workflow end to end
and fix Syna shortcomings discovered in the process. A route or a fixture
alone cannot establish parity. Keep the application and its package models
in [examples/app-center](../../../examples/app-center), reusable Ubuntu
controls and resources in `syna-yaru`, and portable providers independent
of Linux. Follow [ADR 0078](../adr/0078-flutter-crates.md) and
[ADR 0081](../adr/0081-flutter-viewport.md).

## 47.1 — Establish the baseline and agree on the service contract

At the start of this phase the demo covered parts of five upstream paths. Explore and Search
share a shell, Snap and Deb share Details, and Manage uses the same catalog.
Check entry points, parameters and Back behavior against GitHub `main`
under [ADR 0105](../adr/0105-app-center-reference.md). Record the commit
used. For interactive comparisons, run `melos run start` from the prepared
`~/Work/app-center` checkout.

### Reference comparison, 2026-12-25

GitHub `main`, the local checkout's `main` bookmark and the phase 37 pin
all resolved to [2b5dab45](https://github.com/ubuntu/app-center/commit/2b5dab45a6d322bf843f4df64c74c0c7abab7c56).
Ubuntu 26.04.1 has `snap-store` revision 1522, version `0+git.bbc2ed78`.
The 91 intervening commits describe source history. Snap update availability
depends on the tracked channel. The two `store_routes.dart` files
are identical, including all eleven paths and query parsing. The
[upstream changes](https://github.com/ubuntu/app-center/compare/bbc2ed7845d96bb4d0fa8fcad0393e1884d78259...2b5dab45a6d322bf843f4df64c74c0c7abab7c56)
affect what those paths do.

| Area | Changes on main since the installed revision |
| --- | --- |
| Local Deb and Manage | Remove local packages, confirm affected dependents, discover third-party Debs and refresh after transactions. |
| Details | Choose which installed formats to remove and hide the format chooser when only one format exists. |
| Updates | Remove refreshed Snaps from pending updates and request trusted archive packages through PackageKit. |
| Navigation and search | Add Alt+Left for Back and handle autocomplete failures. |
| Packaging | Move the Snap base from core24 to core26. Compare resource mounts separately. |

### First provider workflow at the start of 47.1

The [model](../../../examples/app-center/src/model.rs) stores static strings,
infers package format from an ID prefix and simulates a single timed job.
[Details](../../../examples/app-center/src/screens.rs) hardcodes the version.
The [application](../../../examples/app-center/src/main.rs) installs fixtures
and advances mock work on each frame.

Start with one read-only Search → Details → Back flow. Use owned
metadata, a key combining source and package ID, and explicit operations.
Use the same provider reads and watches for fixtures and Linux results.
Deliver asynchronous results on the UI owner and reject stale completions.

**Check** Replay same-name Snap and Deb entries, out-of-order queries,
an unavailable source, retry and Back. Preserve the query, scroll anchor
and focused result. Keep the demo runnable without Linux services.

## 47.2 — Complete the route inventory

| Outstanding path | First check |
| --- | --- |
| `/local-deb` | Open a local package, inspect metadata and handle an invalid file. |
| `/externalTools` | Exercise available and unavailable tools and return to the caller. |
| `/addons` | Resolve add-ons for the requested context and show an empty result. |
| `/additionalDrivers` | Show applicable choices and the no-driver case. |
| `/mediaSupport` | Show relevant media components and installed state. |
| `/gstreamer` | Resolve a requested codec and cover an unsupported request. |

Confirm each workflow against the reference before implementing it.
Exercise direct entry where supported, keyboard traversal, accessible
actions, Back and focus fallback if the initiating item disappears.
Check that covered routes cannot receive actions or expose duplicate nodes.

## 47.3 — Compare Ubuntu resources and layouts

Compare client areas at 500 × 620 and 1330 × 850. Record differences in
spacing, text wrapping, branding, package imagery, controls and scrolling.
Check installed fonts, icons and colors separately from offline fixtures.
Inspect both system paths and the resource paths visible to the packaged app.

On this Ubuntu host the Yaru GTK 3 and 4 stylesheets import resource URIs.
The [loader](../../../crates/syna-yaru/src/resources.rs) initially read only
direct hex color declarations. Verify the origin of resolved values so a
fallback cannot pass as installed theme coverage.

**Check** Capture Explore, Search, Details, Manage and each added workflow.
Compare navigation and focus at both sizes. Check spoken names, roles,
order, progress and errors with Orca over AT-SPI on Ubuntu.

## 47.4 — Exercise live Linux operations

Follow [ADR 0104](../adr/0104-app-center-backend.md). Ordinary Linux
launches default to live services once implemented. Tests and smoke runs
use mocks regardless of installed services. Verify service availability
and permissions before connecting providers.
Investigate snapd for Snaps, AppStream for metadata and PackageKit for Deb
transactions. Identify any additional services required by the six routes.
Keep ordinary tests and native smoke runs deterministic.

Use a disposable Ubuntu environment with a restorable starting state for
package changes. Exercise install, update and removal. Include authorization
denial, cancellation, failure, retry and changes made outside the app.
Refresh state from the service after each outcome and compare Search,
Details and Manage. Record package versions and the exact reproduction
commands for each tested backend.

## Reproduce the checks

Run from the workspace root. The native check requires a Linux desktop with Vulkan.

```sh
mkdir -p target/phase47/baseline
SYNA_CAPTURE="$PWD/target/phase47/baseline" cargo test --locked -p app-center
WGPU_BACKEND=vulkan cargo run --locked -p app-center -- --smoke
```

The [screen test](../../../examples/app-center/src/checks.rs) now produces 29
CPU captures using offline resources. The native smoke replay drives
search, a simulated failure, retry and Back. Neither changes packages.

On 2026-12-25 at `29017086`, the focused test run passed 14 checks and
skipped one release profiling benchmark. All six captures were produced.
The native Vulkan smoke replay passed with the mock catalog.
At 500 × 620, Explore uses generic product icons and a gradient banner,
Details shows the fixture version, and Manage uses cycling filter buttons.

## Implementation and verification, 2026-12-25

### 47.1

[ADR 0106](../adr/0106-app-center-services.md) keeps the clients in App Center.
Ubuntu search returned VLC twice, Snap `3.0.24-rc1` and Deb `3.0.23-1`.
Direct lookups by Snap name and AppStream ID also returned the two packages.
Window mailbox tests inject a partial failure, a successful retry and a stale
reply. See the [launch guide](../../../examples/app-center/README.md).

### 47.2

All eleven upstream paths have direct entry points. Search shares the shell
and Snap and Deb share Details. Add-ons links to Additional drivers, Media
support and Firmware Updater. Games links to External resources. Local Deb
and GStreamer accept file and resource arguments. Replay checks invalid
files, unsupported codecs, covered actions, Back, Alt+Left and focus return.
Linux reads real metadata. The Ubuntu probe inspected a local gettext-base
Deb, resolved both media packages and returned no additional drivers on
this machine. Mock jobs exercise the install and recovery UI.

At the end of 47.2, open work included the remaining Explore sections and autocomplete, full package
details, ratings, screenshots, format selection, driver selection, and package changes in 47.4.
Driver inspection shows the output
of ubuntu-drivers. Verify external launches and desktop URI integration
in the packaged application.

### 47.3

Compared the source layout and offline CPU captures. The 500 × 620 view
has a 58 px icon rail and one 410 px column. At 1330 × 850 the rail is
210 px and the grid has two columns. Search width is capped at 416 px.
Checked card outlines, icon fallback, wrapping and scroll reachability.
Generic tool icons, cycling search filters and
plain metadata lists still differ from upstream. Long summaries and
translated labels need comparison with a running reference. The local
checkout requests Flutter 3.50.3 and the available SDK was 3.44.2.
Paired Flutter captures remain open.

On Ubuntu, resource tracing showed Ubuntu-R.ttf, installed category PNGs
and the Yaru GTK 3 gtk.gresource bundle under /usr/share. The snap-store
manifest maps themes and icons under $SNAP/data-dir and the runtime under
$SNAP/gnome-platform. gtk-common-themes also uses a resource import.
Verify confinement separately when packaging Syna App Center.

In an isolated Ubuntu X11 session, Orca speech logs over AT-SPI confirmed
Additional drivers and Media support as buttons, Back on both pages and
focus return to each button. The mock failure path announced “Retry loading app details”, Install,
Cancel with 0% progress and “Failed · Retry”. Verify intermediate percentages
and the rest of the routes before accessibility sign-off.


### Explore comparison against the supplied Ubuntu screenshot

The live view now queries the featured category through snapd. At desktop
width it uses the first three Snaps in the banner and the next six in the
grid. The nine names and their order matched the supplied screenshot.
Compact layouts retain all nine in the grid so hiding the artwork keeps
the apps accessible. The Featured, Games, Development and Productivity
links use category queries too.

In the 1330 px Linux capture the 848 × 242 banner begins at y=100 and
the grid at y=370. The client uses the upstream gradient, an outlined
action, store icons and publisher validation.
The [Linux title bar](../adr/0107-client-decorations.md) shares the search row. Check the clear button, drag region and window actions on each
route. The sidebar draws the selected and unselected symbols from the
[upstream Yaru package](../../../examples/app-center/assets/yaru/README.md).
The Manage badge combines refreshable Snaps excluding snap-store and
unblocked PackageKit updates for installed applications in Ubuntu’s DEP-11
catalog. The live
capture showed seven Snap and twelve Deb updates. The count follows the
rows, which are sorted by display name and excluded from Installed apps.
At 1330 px wide the Manage toolbar starts at y=149 and the group at y=210.
The replay checks the 56 px row spacing and captures both wide and compact
layouts with pending updates. See 47.4 below for live update checks.

### Installed apps

Match the package index from upstream AppstreamService by choosing the
first component ID in case-insensitive order when several launchers share
a package. A manual third-party Deb outside the catalog needs a desktop
entry. The system switch controls only Snaps with no apps. Open uses
the desktop file reported by snapd for application Snaps other than the store.
The desktop toolbar groups search, package type, the system switch and the
six sort choices. The choices expand inline. Missing dates sort last.
Verify the packaged launcher and confined access to dpkg file lists separately.

### Switching tabs

Start the category and installed-package queries in parallel. Explore and
Featured share a feed. Reuse public category metadata for 24 hours under
the XDG cache directory. Keep tab results for the current process and preload
the first twelve icons of each feed behind visible requests. Search remains
debounced and independent. A prepared tab opens in one frame and slides
up by ten percent of its height. Replaying a tab switch checks that the
catalog is available before the animation finishes. Uncached startup still
depends on local services and the network.


On an isolated X11 desktop with Xfwm, the Linux controls maximized a
1330 × 850 client to 1600 × 1000, restored it, hid it on minimize, moved
it by a title drag and closed it. Dragging the lower right edge resized the
client to 1420 × 930. Pointer replay visited all catalog tabs, searched,
cleared the query and returned to Explore. A deterministic host test
checks the position at the start, midpoint and end of the transition.
Wayland window-manager behavior still needs native verification.

## 47.4 implementation and verification, 2026-12-27

Rechecked GitHub main and the local Ubuntu checkout at `2b5dab45`.
Keep the [service boundary](../adr/0106-app-center-services.md).
[Transaction workers](../../../examples/app-center/src/transactions.rs)
use PackageKit transactions and snapd changes with per-request cancellation.
The Rust snapd client lacks an interactive authorization header and drops
common IDs in store responses. The Linux client therefore also sends
HTTP requests over the same snapd Unix socket for these operations.
Only writes request interactive authorization. The typed client polls
change progress. Its 0.2.2 status enum lacks the transient Undo state.
Retry only that specific decoding error while snapd rolls back.

The review freezes package keys. Simulate Deb changes again on approval
and reject a changed plan, including a different local Deb digest.
The UI refreshes inventory and offers after each outcome. The mock
mailbox test checks that cancellation wins over late progress and retry
returns to review. A second test reconciles external changes by package
source across Search, Details and Manage and preserves the unavailable
source during a partial outage.

See the [guest instructions](../../../examples/app-center/validation/README.md)
for exact commands and versions. Using a private X11 display in the 26.04
guest, clicked Install and confirmed hello-world stable. Snapd listed
6.4 revision 29 and Details changed to Uninstall. Confirmed removal and
verified that snapd no longer listed the Snap and Details offered Install.
Repeated with a local hello 1.0 Deb. The review showed the digest,
metadata and PackageKit action. The local page changed to Installed 1.0
and Uninstall. Confirmed removal and checked dpkg-query. These sessions
ran as root inside the container. PackageKit denial was separately
verified as the unprivileged guest user. Both test guests were deleted.

The Ubuntu live checks covered VLC in both formats, category artwork,
update offers, media packages and local Deb inspection. A 1330 × 850
native VLC session loaded live metadata and screenshots and reached
the review without applying changes. A focused Xvfb window with Mesa
Vulkan passed the mock smoke replay. Unfocused Xvfb runs can stall before
the first keyboard action.

Explore now includes Games and four additional feeds, 20 category
links, and catalog suggestions. Games includes the six upstream bundles.
Details uses live screenshots, descriptions, licenses, channels, AppStream
common IDs and package names. Ratings and the Games chart require an
explicit request before sending a user and machine hash to Ubuntu.
Wire tests use fabricated messages. No user's ratings were sent or erased.

### Desktop comparison and remaining checks

Built a copy of upstream `2b5dab45` with its pinned Flutter 3.50.3
and locked dependencies. Ran both applications on isolated X11 displays
with Yaru, software Vulkan for Syna and live package queries. At 1330 × 850
both showed the same Explore picks and 19 updates in Manage. The desktop
accent was green. The Flutter window stopped at 852 × 652, so the 500 × 620
comparison covers Syna only. Twelve wheel ticks scrolled farther in Syna.
Icon sources, text rasterization and focus outlines still differ.

The workspace run passed 966 tests. App Center passed 40 ordinary tests,
five opt-in Ubuntu checks and the native mock replay. Generated 29 offline
captures. Clippy and the localization check passed. Exercised all eleven
routes at both widths with Orca and AT-SPI against mocks. Live transaction
speech and graphical PolicyKit approval remain unverified. Other open
checks include driver installation on applicable hardware, live ratings
changes, desktop URI dispatch, Wayland and confined Snap resources.

## 47.4 follow-up, 2026-12-27

The installed Ubuntu Snap now reports revision 1552, version
`0+git.2b5dab45`, base core26. Its source revision matches the reference.
The checks below supersede the earlier outstanding desktop and graphical
authorization checks. See [reproduction commands](../../../examples/app-center/validation/README.md).

- **Desktop entry and activation.** With private XDG directories, GIO
  opened Media Support, VLC and a local Deb with spaces in the filename.
  The updates shortcut opened Manage. All used one X11 window. Under
  xfwm4 a second invocation restored the minimized window and it became
  active with the same window ID. The [presentation request](../adr/0108-present-window.md)
  also works through the headless mailbox. A pending launch leaves the
  current review intact and navigates after it closes.
- **Wayland.** Weston 14.0.2 with the kiosk shell and software Vulkan
  passed the native mock replay with DISPLAY unset for App Center.
  Compositor-specific focus and positioning remain outside this check.
- **Authorization.** Installed local hello 1.0 through the graphical
  PolicyKit agent as uid 1000 in a fresh 26.04 guest. Cancelled the
  removal prompt, observed error 48, retried and approved removal.
  PackageKit recorded both grants and dpkg-query verified each result.
  AT-SPI exposed Applying changes, the error, Retry and Changes complete.
  Deleted the guest and its snapshot.
- **Deb inventory.** In the installed reference's Snap shell, Yaru icons,
  gtk.gresource, Ubuntu Regular, AppStream and snapd were visible. Host
  dpkg lists and status were inaccessible. Manage now uses PackageKit
  GetPackages, GetFiles and GetDetails. The live check returned 57 Deb
  entries including four third-party apps and 55 sizes. Both native
  clients showed 19 updates. GetDetailsLocal matched dpkg-deb on package
  name, version and architecture for gettext-base. These checks cover
  the reference runtime and the standalone Syna binary separately.
- **Drivers and ratings.** The system bus client reads branch package sets
  from com.ubuntu.Drivers and falls back to the CLI when the service is
  absent. Fixtures cover built-in drivers, branch switching, shared
  packages, updates and removal. The physical machine returned no
  candidates. The ratings client authenticated, fetched, changed a vote,
  deleted and fetched again over an in-memory HTTP/2 link. Chart results
  now resolve independently of the Games tab and require screenshots.
- **Scroll comparison.** On Xvfb a synthetic X11 wheel press moved the
  first separator by 44 px in Syna and 53 px in Flutter. Release moved
  it another 44 px only in Syna. Winit 0.30.13 translates both synthetic
  button events. Avoid timing-based suppression that could discard real
  scrolling. The row spacing was 56 px in both applications.

The workspace suite passed 972 tests before the final PackageKit changes.
The final App Center run passed 47 offline tests and regenerated 29
captures. All five opted-in Ubuntu checks passed with the revised
inventory and local metadata. Workspace build, Clippy, localization and
desktop-file validation passed.

## Phase 47 implementation closeout

On 2026-12-27 the standalone Linux application covered all eleven routes
at upstream main `2b5dab45`. Ordinary launches use live services. Offline
tests and smoke runs use fixtures. The earlier measurements above record
successive builds. The following results supersede the earlier open checks.

- **Desktop and input.** Both clients showed 19 updates with 56 px rows
  at 1330 × 850. After adjusting discrete Linux wheel input, a synthetic
  button press moved the first Manage separator from 210 to 157 px in
  Syna and 216 to 163 px in Flutter. Fractional and pixel deltas retain
  their precision. XTest release still produces a second step through
  winit. Check physical wheel input before changing event handling.
- **Confinement.** A local amd64 core26 Snap ran under an enforcing
  AppArmor profile in Ubuntu 26.04 with software Vulkan and manually
  connected interfaces. It loaded packaged Yaru GTK resources and
  Ubuntu Regular. AppStream needed a writable per-user cache, the MIME
  database and a bundled timeout executable. The Search format selector
  returned VLC as both a Snap and a Deb. Enabling the Ubuntu DEP-11
  64 px icon catalog supplied all four Deb result icons. A second launch opened Manage
  in the same window and displayed installed apps and a Vim update.
  The [guest procedure](../../../examples/app-center/validation/README.md#strict-snap-and-driver-switching)
  builds a validation package only. Store publication and automatic
  connection of privileged interfaces were outside this check.
- **Additional Drivers.** A simulated device on the guest system bus
  supplied two branches. The confined GUI used real PackageKit to replace
  hello-traditional 1.0 with hello 2.10-5build1 and sl 5.02-1build1,
  displayed the restart prompt and removed both packages on request.
  Unresolvable branches are now excluded from the available actions.

The final workspace run passed 975 tests with 67 ignored, including
49 passing offline App Center tests. The five opt-in Ubuntu read checks
passed separately. Workspace build, Clippy, App Center formatting, shell
syntax and desktop entry validation passed. The disposable guest and
its clean snapshot were deleted.

Physical driver changes and production rating writes require suitable
hardware and a consenting account. The comparisons still show differences
in icon sources, glyph rendering and focus outlines. These limits remain
in [TODO](../../../TODO.md#2-implemented-but-insufficiently-verified).
