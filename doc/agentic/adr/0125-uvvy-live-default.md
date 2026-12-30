# 0125 — Start Uvvy live by default

Accepted 2026-12-29 · [Phase 48.4](../plan/48-uvvy.md#484--live-telegram-and-matrix-in-one-inbox) · [Phase 48.9](../plan/48-uvvy.md#489--package-and-verify-across-hosts)

The user chose a normal release build with both Telegram and Matrix
available. This replaces the startup opt-in from [ADR 0118](0118-uvvy-local-integration-tests.md).
Its restriction on connecting real accounts during testing remains in force.

Uvvy restores sessions on a no-argument launch. The previous `live` feature
and `--live` argument are retired. Enabling the `fake` feature alone leaves
startup unchanged. Passing `--fake-data` first selects fixtures in that
build. Invalid arguments and requests for unavailable fixtures must fail
before opening the credential store. Exercise both configurations in tests.

Use native GitHub Actions runners for Linux x64, macOS Apple Silicon
and Windows x64 release builds. Keep credentials out of these artifacts.
For local Windows checks on Linux, cross-compile with MinGW-w64 and run a
separate fixture build under Wine. These checks cover rendering and replay.
Native sign-in, session persistence, packaging and the broader D12
acceptance targets remain separate.
