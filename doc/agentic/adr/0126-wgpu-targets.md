# 0126 — Compile one wgpu backend per target

Accepted 2026-12-29 for [phase 35](../plan/35-resource-optimization.md#windows-host) and [Uvvy](../plan/48-uvvy.md#489--package-and-verify-across-hosts).

The user chose DX12 on Windows, Vulkan on Linux and Metal on macOS.
This settles the default left open in [ADR 0072](0072-windows-baselines.md).
The Windows [comparison build](../../windows.md) can still opt into Vulkan.

Keep the selection in [syna-wgpu](../../../crates/syna-wgpu/Cargo.toml)
so applications inherit it. Disable Vello's defaults because its
`wgpu_default` feature enables all wgpu defaults transitively. A runtime
`WGPU_BACKEND` filter only restricts adapter selection after compilation.

All targets use WGSL input. The desktop builds need just one Naga output
each, HLSL for DX12, SPIR-V for Vulkan and MSL for Metal. Check the resolved
features with `cargo tree --locked -p syna-wgpu --target <triple> -f "{p} {f}"`.
The backend unit test checks the compiled set without opening a device.

Keep Metal for iOS and WebGPU for browser builds. When the GPU crate is
selected, use Vulkan for Android and FreeBSD and GLES for Emscripten.
The [mobile hosts](0097-mobile.md) retain their existing CPU paths.
