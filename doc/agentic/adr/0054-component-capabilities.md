# 0054 — Component capabilities through ECS services

Accepted 2026-12-19 · Phases [32.4](../plan/32.4-component-capabilities.md) · [32.5](../plan/32.5-portable-host.md) · [32.6](../plan/32.6-markdown-migration.md)

**5C+A.** Component authors provide optional service interfaces. Mounting registers capabilities against live ECS owners below the declarative layer. Imperative and declarative consumers share discovery, routing and disposal. Keep app-specific policy in applications.

Adding every service to [Instance](../../../crates/syna-declarative/src/lib.rs) would tie unrelated components to a growing interface. Verify a complex custom provider alongside a field and reject requests for removed owners.
