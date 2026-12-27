# 0116 — Evaluate matrix-sdk and matrix-sdk-ui

Accepted for evaluation 2026-12-27 · [Phase 48.1](../plan/48-uvvy.md#481--reference-walkthrough-and-dependency-probes) · [D7b](../plan/48-uvvy-decisions.md)

The user approved [matrix-sdk](https://docs.rs/matrix-sdk/) and
[matrix-sdk-ui](https://docs.rs/matrix-sdk-ui/) for the first Matrix
integration probe. Evaluate the SDK's session, sync and encryption support.
Adapt room lists and timeline updates into Uvvy's shared view models.
Keep rendering in [native Syna descriptors](0114-uvvy-descriptors.md).

Verify independent authentication, room ordering, paging and cancellation
alongside Telegram. If the higher-level APIs constrain these workflows,
compare using the core SDK alone and maintaining projections in Uvvy.
The probe leaves the shipping configuration open.
