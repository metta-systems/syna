#!/usr/bin/env bash
set -euo pipefail
app=${1:-counter}
if [[ $# -gt 0 ]]; then shift; fi
case "$app" in
    counter) package=host-demo; product=SynaCounter ;;
    markdown) package=markdown-window-ecs; product=SynaMarkdown ;;
    *) echo "Choose counter or markdown" >&2; exit 1 ;;
esac
export SYNA_PRODUCT="$product"

configure_bundle() {
    plutil -replace CFBundleExecutable -string "$product" "$1"
    if [[ "$app" == markdown ]]; then
        plutil -replace CFBundleName -string "Syna Markdown" "$1"
        plutil -replace CFBundleIdentifier -string dev.syna.markdown "$1"
        plutil -insert SynaVerticalPanScroll -bool YES "$1"
    fi
}

target=aarch64-apple-ios-sim
if [[ $# == 3 ]]; then target=aarch64-apple-ios; fi
# Use nightly rust-src when the prebuilt target std is unavailable.
flags=(--locked --target "$target" --target-dir target)
if ! rustup target list --installed --toolchain nightly | grep -qx "$target"; then
    flags+=(-Zbuild-std=std,panic_abort)
fi
cargo +nightly build "${flags[@]}" \
    -p "$package" --no-default-features --example "ios-$app"
library="$PWD/target/$target/debug/examples/libios_${app}.a"
if [[ "$target" == aarch64-apple-ios ]]; then
    project=target/mobile/ios-device/$app
    mkdir -p "$project/native"
    cp crates/syna-host-ios/native/* "$project/native/"
    cp examples/host/mobile/{Info.plist,ios.yml} "$project/"
    configure_bundle "$project/Info.plist"
    plutil -remove UIDeviceFamily "$project/Info.plist"
    plutil -replace CFBundleIdentifier -string '$(PRODUCT_BUNDLE_IDENTIFIER)' "$project/Info.plist"
    ln -sf "$library" "$project/libios_app.a"
    cd "$project"
    xcodegen generate --spec ios.yml
    xcodebuild -project "$product.xcodeproj" -scheme "$product" -configuration Debug \
        -destination "id=$1" -derivedDataPath "$PWD/build" -allowProvisioningUpdates \
        DEVELOPMENT_TEAM="$2" PRODUCT_BUNDLE_IDENTIFIER="$3" build
    xcrun devicectl device install app --device "$1" "build/Build/Products/Debug-iphoneos/$product.app"
    exec xcrun devicectl device process launch --device "$1" --console "$3"
fi

sources=(crates/syna-host-ios/native/*.m)
bundle="target/mobile/$product.app"
if [[ "$app" == counter && "${SYNA_IOS_SMOKE:-0}" == 1 ]]; then
    sources+=(examples/host/mobile/smoke.m)
    bundle=target/mobile/SynaSmoke.app
fi
mkdir -p "$bundle"
cp examples/host/mobile/Info.plist "$bundle/"
configure_bundle "$bundle/Info.plist"
if [[ "$app" == counter && "${SYNA_IOS_SMOKE:-0}" == 1 ]]; then
    plutil -replace CFBundleIdentifier -string dev.syna.counter.smoke "$bundle/Info.plist"
fi
xcrun --sdk iphonesimulator clang -target arm64-apple-ios15.0-simulator -fobjc-arc \
    -Icrates/syna-host-ios/native "${sources[@]}" "$library" \
    -framework Metal -framework UIKit -framework CoreGraphics -framework QuartzCore -framework Foundation \
    -framework Security -framework CoreFoundation -o "$bundle/$product"
