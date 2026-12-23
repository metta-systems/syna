#!/usr/bin/env bash
set -euo pipefail
case "$(uname -s)" in
    Darwin)
        sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
        host=darwin-x86_64
        export JAVA_HOME="${JAVA_HOME:-/Applications/Android Studio.app/Contents/jbr/Contents/Home}"
        ;;
    Linux)
        sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
        host=linux-x86_64
        ;;
    *) echo "Use a macOS or Linux build host" >&2; exit 1 ;;
esac
ndk="${ANDROID_NDK_HOME:-/opt/homebrew/share/android-ndk}"
tools="$ndk/toolchains/llvm/prebuilt/$host/bin"
export PATH="${JAVA_HOME:+$JAVA_HOME/bin:}$sdk/build-tools/${ANDROID_BUILD_TOOLS:-36.0.0}:$PATH"
jar="$sdk/platforms/android-37.0/android.jar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$tools/aarch64-linux-android30-clang"
if [[ ! -x "$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" || ! -f "$jar" ]]; then
    echo "Check ANDROID_NDK_HOME and install Android SDK Platform 37.0 under $sdk" >&2
    exit 1
fi
cargo +nightly build --locked --target aarch64-linux-android --target-dir target \
    -p host-demo --no-default-features --example android-counter

out="$PWD/target/mobile"
mkdir -p "$out"
stage=$(mktemp -d "$out/build.XXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage"/{classes,dex,lib/arm64-v8a}
"$tools/llvm-strip" --strip-debug target/aarch64-linux-android/debug/examples/libandroid_counter.so \
    -o "$stage/lib/arm64-v8a/libsyna_app.so"
javac --release 17 -classpath "$jar" -d "$stage/classes" crates/syna-host-android/native/*.java
d8 --min-api 30 --lib "$jar" --output "$stage/dex" "$stage"/classes/dev/syna/host/*.class
aapt2 link -I "$jar" --manifest examples/host/mobile/AndroidManifest.xml -o "$stage/base.apk"
cd "$stage"
zip -q base.apk lib/arm64-v8a/libsyna_app.so
zip -qj base.apk dex/classes.dex
zipalign -P 16 4 base.apk aligned.apk
# Local debug signing only. Reuse the key for adb install -r.
key="$out/debug.jks"
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -alias debug -keyalg RSA -keysize 2048 -validity 3650 \
        -keystore "$key" -storepass android -keypass android -dname 'CN=Syna Debug'
fi
apksigner sign --ks "$key" --ks-pass pass:android --out "$out/counter.apk" aligned.apk
apksigner verify "$out/counter.apk"
