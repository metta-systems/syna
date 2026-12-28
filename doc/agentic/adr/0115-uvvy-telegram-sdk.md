# 0115 — Evaluate tdlib-rs with Tokio

Superseded by [0123](0123-uvvy-grammers.md) on 2026-12-28 · Accepted for evaluation 2026-12-27 · [Phase 48.1](../plan/48-uvvy.md#481--reference-walkthrough-and-dependency-probes) · [D7a](../plan/48-uvvy-decisions.md)

The user approved [tdlib-rs](https://docs.rs/crate/tdlib-rs/1.4.0)
and Tokio for the first Telegram integration probe. Pair the bindings
with their supported native TDLib version. Keep both behind the Telegram
adapter. Use one worker for the [TDLib receive loop](https://core.telegram.org/tdlib/docs/td__json__client_8h.html)
and dispatch by client ID so awaiting a request cannot stall delivery.

Check concurrent requests, independent login states, shutdown and native
packaging alongside Matrix. Compare the alternative `tdlib` bindings if
coverage or packaging fails. A lower-level Rust client would require more
session management. Revisit the shipping choice after the probes.
