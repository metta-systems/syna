# 0066 — Named presentation states

Accepted 2026-12-19 for [phase 33.1](../plan/33.1-named-states.md), extending [shared styling](0065-style-authoring.md).

1. **1A.** Evaluate independent boolean predicates in the existing reactive graph. Multiple states may apply. Later states win per property, with inner scopes following outer ones. Named rules override ordinary sheets and yield to local declarations and explicit ECS claims. Interaction flags and behavior remain independent.
2. **2A.** Match directional transitions within one declaring scope. Exact source and destination pairs outrank wildcard entry or exit, then fall back to property timings. Use the transition for the property affected by a state change. New mounts start at their current target. Retarget from the current sample, preserving playhead reversal for matching renderer timings. Reduced motion always settles.
3. **3A.** Keep typed snapshots and resolution in `syna-style`. Rust supplies booleans and markup uses existing expressions. Predicates cannot read presentation state, avoiding cycles through style evaluation. Validate names, endpoints and rules before installing a candidate. Keep general behavioral state machines outside this API.
