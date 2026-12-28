# Phase 49 — Metta host

[ADR 0104](../adr/0104-metta-host.md) · [Port checklist](../future-plan.md#vesper-surfaces-input-and-composition)

## 49.1 External program

Use a sibling Vesper checkout, its nightly Rust toolchain, Alruna, rust-objcopy
and QEMU AArch64. Keep the target application in a separate Cargo workspace
so desktop builds need no Vesper checkout.

1. Discover the program's hard-float metadata during compilation and image assembly.
2. Build the program with Vesper's runtime, allocator, logging and Meddle imports.
3. Bundle it alongside the normal services and boot the image on an emulated Pi 3.
4. Require the guest to allocate and check a vector, execute floating-point
   arithmetic and report the checked result through the log server. Fail on timeout.

## 49.2 Headless counter

1. Convert the counter's dependency chain to `no_std` and `alloc`, including
   the layout and text types exposed by `syna-core`. Keep inspection buildable.
2. Share one replay between the desktop counter and the external Metta guest.
   Compare direct property writes and signal bindings through reparenting,
   inherited style changes, an increment and a repeated write.
3. Check expected labels, sizes and idle passes on both targets. Run the
   focused host suites, target Clippy and `just metta-probe`. Require the
   log server to report the counter result after the startup checks.

## Remaining milestones

49.3 adds layout, widgets and static
localization. 49.4 verifies bundled fonts and shaping. 49.5 compares CPU
frames with desktop output. 49.6 maps a compositor surface. 49.7 routes input
and wakeups. 49.8 validates damage, animation and idle behavior. 49.9 checks
multi-client isolation and teardown. 49.10 measures on hardware.

## 49.1 reproduction and result

Run `just metta-probe` from Syna with the two checkouts named `syna` and
`vesper` in the same directory. Use the matching Alruna changes in Vesper.
The `local` source in [sources.compdl](../../metta/sources.compdl) leaves
the developer checkout in place. Alruna patches the guest's dependencies to
Vesper, builds the external package with the user-fp profile and locates its
hard-float binary when building Kickstart. The probe image includes
`images/vesper.compdl` without modifying the normal boot list.

On 2026-12-28 the emulated Pi 3 logged
`I syna-probe: syna-probe PASS samples=1024 sum=262400`. The probe mapped
one 2 MiB heap Frame from a 4 MiB memory grant. The ELF contained an AArch64
`fadd` and measured 35,711 bytes of text, 152 of data and 2,657 of BSS
with `rust-size`. Inspect `vesper/target/syna-qemu/boot.log` after the run.
This verifies external startup and services only. No toolkit code or physical
board was exercised.

## 49.2 results

On 2026-12-28 `cargo run -p counter` and `just metta-probe` ran the same
[replay](../../../examples/counter/src/lib.rs). Both checked all seven pass
counts per frame, direct versus bound output and inherited sizes (18 → 16).
QEMU reported `counter PASS frames=3 final=Count: 1 idle=[0, 0, 0, 0, 0, 0, 0]`.
The guest retained the 2 MiB heap and 4 MiB memory grant.

The five converted crates are `syna-reactive`, `syna-world`, `syna-layout`,
`syna-text` and `syna-core`. Hash tables use hashbrown. Layout uses libm and
the font dependencies build without the standard library. The counter uses
fallback label measurements. Shaping with actual fonts is still a 49.4 check.

The release probe ELF has 1,097,676 bytes of code and 3,367,950 bytes of
read-only data (`rust-size -A`). The linked layout path includes Parley and
Harfrust even with no font engine installed. Recheck this baseline with
bundled fonts. These section sizes exclude debug information and do not
measure live heap consumption.
