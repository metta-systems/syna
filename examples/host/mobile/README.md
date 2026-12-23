# Run the mobile examples

Run these recipes from the workspace root with Rust nightly installed.
Tap the counter to increment it. Background the app and return while the
process is alive to check that the count survives.

## Android

Start an ARM64 emulator in Android Studio. Install SDK Platform 37.0,
Platform Tools, Build Tools 36.0.0 and the NDK. The build uses Java 17 or
later and defaults to Android Studio's bundled JDK on macOS.

```sh
rustup target add --toolchain nightly aarch64-linux-android
just android-run
```

Set `ANDROID_HOME` for a custom SDK location and `ANDROID_NDK_HOME` for an
NDK outside `/opt/homebrew/share/android-ndk`, such as the versioned directory
under the SDK's `ndk/`. Set `ANDROID_SERIAL` if multiple devices are connected.
`just android-build` produces `target/mobile/counter.apk` and a local debug
signing key. Keep the key for subsequent installs. Use `adb shell input tap
540 1150` to exercise the touch path on a 1080 × 2400 emulator.

## iOS Simulator

Use Xcode on Apple Silicon with an installed iOS Simulator runtime.
Boot an iPhone in Simulator, then run the following commands.

```sh
rustup component add --toolchain nightly rust-src
just ios-run
```

Pass a device UDID to `just ios-run` if several simulators are booted.
`just ios-build` creates `target/mobile/SynaCounter.app`. It builds the
standard library from source if the nightly simulator target is missing.

A separate smoke app sends a synthetic press and release directly to the
view on each activation. It bypasses UIKit touch delivery.

```sh
SYNA_IOS_SMOKE=1 just ios-build
xcrun simctl install booted target/mobile/SynaSmoke.app
xcrun simctl launch booted dev.syna.counter.smoke
```

## Physical iPhone

Install XcodeGen, sign in to Xcode with a development team and pair an
iPhone with Developer Mode enabled. Install nightly rust-src as above.
Use the phone's UDID from `xcrun devicectl list devices`, your development
team ID and a dedicated bundle identifier. Keep the phone unlocked.

```sh
just ios-device "$UDID" "$TEAM_ID" "$BUNDLE_ID"
```

This generates an Xcode project in `target/mobile/ios-device`, allows Xcode
to update provisioning, installs the counter and attaches the console.
Reusing a bundle ID replaces the corresponding app. If the screen locks
after installation, unlock it and run
`xcrun devicectl device process launch --device "$UDID" --console "$BUNDLE_ID"`.

The iOS host tries Metal on the first frame. Debug builds log the first
successful presentation. If the adapter lacks Vello support or rendering
returns an error, the host logs the reason and switches that view to CPU.
Both paths keep the same application and input state.

## Markdown on iOS

The optional final argument selects the ECS Markdown reader. Omit it for
the counter. Use a separate bundle ID to keep both on the same phone.

```sh
just ios-run booted markdown
just ios-device "$UDID" "$TEAM_ID" "$BUNDLE_ID" markdown
```

The reader opens the bundled night-sky guide. Swipe vertically to scroll,
tap Theme or Aa to change the presentation, and rotate to landscape to
show the outline on wider screens. The Edit button switches modes, but
native keyboard input and file picking are still pending.

The Markdown bundle sets `SynaVerticalPanScroll` in its Info.plist. This
opts into single-finger vertical pans as logical-pixel scroll events.
Taps and horizontal drags retain pointer behavior. This works for a single
scroll target and does not provide inertia or nested scroll routing.

## Reuse the hosts

Replace `host_demo::Counter::touch()` in [android.rs](android.rs) and
[ios.rs](ios.rs) with a constructor for your `syna_host::Application`.
The export macros create an instance per native view. The build scripts
show how to package the Java view with a Rust shared library and the
UIKit view with a Rust static library. Use your own app identifiers and
signing configuration when packaging a separate application.
