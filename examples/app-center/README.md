# App Center

Run the standalone application from the workspace root with
`cargo run -p app-center`. Ordinary Linux launches query real services.
**Confirming an operation can change packages on your computer.**
Use `--mock` for demonstrations. External resource buttons open the
browser or Firmware Updater on request.

```sh
cargo run -p app-center -- --search "web browser"
cargo run -p app-center -- --snap vlc
cargo run -p app-center -- snap://vlc
cargo run -p app-center -- appcenter://addons/media-support
cargo run -p app-center -- --updates
cargo run -p app-center -- --gst 'H.265 decoder|gstreamer1(decoder-video/x-h265)()(64bit)'
cargo run -p app-center -- --route '/search?query=vlc'
cargo run -p app-center -- --route '/deb?deb=org.videolan.vlc'
cargo run -p app-center -- --route '/snap?snap=vlc'
cargo run -p app-center -- --route /manage
cargo run -p app-center -- --route /addons
cargo run -p app-center -- ./example.deb
cargo run -p app-center -- --mock --route '/gstreamer?resources=Video%20decoder%7Ch264'
```

Launch arguments also accept a bare Snap name and repeated `--gst` values.
The upstream `--unified-details` flag is accepted because both formats
already use the same page. On Linux, subsequent live launches on the same
session bus present the existing window. During review or installation the
most recent destination waits until the review closes. A launch without a
destination keeps the current page. Mocks always use independent windows.

The optional [desktop entry](desktop/org.syna.AppCenter.desktop) supplies
a launcher, an updates action and handlers for local Deb files, `snap://`
and `appcenter://`. To make it available, put the `app-center` executable
on the desktop session's PATH and install the entry under
`$XDG_DATA_HOME/applications` (usually `~/.local/share/applications`).
The application never sets the default handler itself.

Use Alt+Left or Back to return. Use `--mock` for offline exploration.
The mock local file is `sample.deb`. Non-Linux hosts, `--fail-once`,
`--smoke` and normal unit tests use fixtures. The smoke replay closes on
completion. The optional Ubuntu checks explicitly contact local services.

```sh
cargo test -p app-center
cargo run -p app-center -- --smoke
cargo test -p app-center ubuntu_ -- --ignored --nocapture
cargo test -p syna-yaru installed_yaru -- --ignored
```

Set `SYNA_TEST_DEB` to an existing Deb path to include a local metadata
check in the ignored Ubuntu tests.

Linux loads the navigation tabs in parallel. Public Snap category metadata
is cached for 24 hours under `$XDG_CACHE_HOME/syna-app-center` (default
`~/.cache/syna-app-center`). Search terms, installed packages and update
offers stay out of that cache. Manage → Check for updates refreshes the
rows and sidebar badge together. Each row pairs the installed version with
the version offered by snapd or PackageKit. Deb updates use the Ubuntu
DEP-11 catalogs in `/var/lib/swcatalog/yaml/*.yml.gz`. Update all freezes
the list when review opens. A mixed batch applies
Deb changes together and then processes Snaps individually. Cancellation
or failure may leave earlier changes installed.

Installed apps lists Ubuntu AppStream components and manually installed
third-party Debs that ship desktop entries. Show system snaps includes Snaps
with no apps. The sort menu uses names, byte counts, Snap install dates and
Deb release dates. Unknown dates sort last. Open uses `gio launch` with
the installed Snap desktop file. Manage refreshes after transactions
and on return to the window.

Install, Uninstall and Update open a review page. PackageKit simulates
Deb changes, including affected dependencies. The worker repeats the check
on confirmation and stops if the plan or local file digest has changed.
Snap requests show the package and selected channel. Classic Snap installs
carry an additional warning. The system services control authorization.
Use [the disposable guest checks](validation/README.md) to test mutations.

Details reads AppStream and Snap Store metadata and looks up other
formats by common ID and package name. Choosing Load ratings in Details or Games
sends the SHA-256 hash of the username and machine ID to ratings.ubuntu.com.
Choosing a recommendation submits a vote for the installed revision.
Deleting ratings affects the whole ratings account and requires confirmation.
About fetches the public contributor list for ubuntu/app-center from GitHub on demand.

The Linux header includes the native window actions. Drag empty header space to move the window.

Live artwork comes from the Snap Store over HTTPS. The application caches
decoded icons in memory. Details supports PNG and JPEG screenshots.
Unsupported formats, oversized images, other origins and failed downloads use a local fallback. Mock runs skip downloads.

Additional drivers reads branch package sets from `com.ubuntu.Drivers`.
When that service is absent, `ubuntu-drivers devices` supplies metapackage
names. PackageKit checks installed versions and updates. Branch changes
use the same review and confirmation flow as other Deb operations.

Linux uses snapd, PackageKit over the system bus, appstreamcli and timeout.
Manage reads installed versions, launcher paths and sizes from PackageKit.
Local Deb inspection prefers dpkg-deb for maintainer information and falls
back to PackageKit's GetDetailsLocal. Desktop accent discovery uses
`gsettings` when available. External links use xdg-open.
See [Yaru discovery](../../crates/syna-yaru/README.md) for fonts, icons
and GTK colors. [Phase 47](../../doc/agentic/plan/47-app-center.md) tracks
the upstream reference, screenshots and remaining parity work.
