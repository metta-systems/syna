# ADR 0077 — Flutter as the Rust adapter target

Accepted 2026-12-20 for [phase 37](../plan/37-flutter-catalog.md), following [ADR 0039](0039-flutter-adapter.md).

Target Flutter’s developer experience and behavior in Rust. Use Butterfly as a reference for Rust ergonomics. A source compatibility layer or separate Butterfly port would test a different API and add maintenance costs. Exclude both from the phase.

Use Ubuntu’s Flutter App Center as the source for one Rust port. Compare how screens are authored and how they behave, then inspect the resulting ordinary Syna ECS entities. Record missing capabilities and required workarounds. See [ADR 0078](0078-flutter-crates.md) for the crate boundaries and provider sequence.
