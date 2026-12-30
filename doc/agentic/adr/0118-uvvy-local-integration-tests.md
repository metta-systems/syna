# 0118 — Test Uvvy protocol integrations locally

Accepted 2026-12-28 · [Phase 48.4](../plan/48-uvvy.md#484--live-telegram-and-matrix-in-one-inbox) · [D8](../plan/48-uvvy-decisions.md)

The user chose to build both integrations and test locally only for now.
Use synthetic accounts, loopback services and offline Telegram sender
pools under [ADR 0123](0123-uvvy-grammers.md). Keep real credentials, existing user profiles and live
services out of these checks. [ADR 0125](0125-uvvy-live-default.md) supersedes
the original connected-mode opt-in for application startup only.

Dedicated accounts with private write targets and read-only checks on
dedicated accounts were considered. Both require separate authorization
before connecting. Record live reads and writes as unverified, including
confirmation from independent clients. Local results alone cannot satisfy
the live exit checks.
