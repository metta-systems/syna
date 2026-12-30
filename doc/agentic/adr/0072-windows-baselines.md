# ADR 0072 — High-refresh validation across hosts

Accepted 2026-12-20 for [phases 35.5 and 35.6](../plan/35-resource-optimization.md#windows-host).

The internal Mac display runs at 60 Hz. The user proposed two additional routes alongside Windows. Try the Mac with the 140 Hz monitor over HDMI and Linux on the same PC as Windows. Any verified host with an active 120 Hz mode can start display measurements. Windows bring-up remains an independent goal.

Check the actual adapter, cable and resolution before scheduling measurements. Record other rates separately. A panel rating or a list of supported modes cannot establish active timing.

Continue with [winit](../../../crates/syna-host-winit) and [wgpu through Vello](../../../crates/syna-wgpu/src/lib.rs). Preserve the shared application and headless paths from [ADR 0011](0011-host-ui.md). Compare Direct3D 12 and Vulkan on the same Windows GPU where supported. Leave production backend selection open until measured.

A single cross-platform baseline would mix CPU, drivers, power policy and presentation behavior. Keep the existing macOS Metal numbers as reference data. Repeat CPU workloads on Windows as well. The 8.33 ms target is common across hosts. A 60 Hz run can validate functionality and provide a control, but cannot demonstrate 120 Hz presentation.

[ADR 0126](0126-wgpu-targets.md) selects DX12 for standard Windows builds.
Enable Vulkan explicitly for the comparison above.

## Startup and sustained pacing

On 2026-12-20 the user accepted the [observed macOS startup stutter](../plan/35-resource-optimization.md#window-opening-and-activation). It was not noticeable enough to warrant further investigation. Keep regular activation and immediate motion. Report the first animation separately and assess the 120 Hz target on subsequent animations. First-frame correctness and startup time checks still apply.
