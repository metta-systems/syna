# Repository Guidelines

## Project Structure

This checkout currently has no source files or project manifest. As the project grows, keep Rust application code under `src/`, integration tests under `tests/`, and checked-in fixtures or other assets in clearly named directories. Put unit tests beside the code they cover.

## Build, Test, and Development

This repository does not yet define build or test commands. Once a `Cargo.toml` is added, use the commands defined by the project; the standard Rust checks are:

- `cargo build` to compile the project.
- `cargo test` to run unit and integration tests.
- `cargo clippy` to identify common correctness and style issues.

If a `justfile` is introduced, document and prefer its equivalent recipes (for example, `just build` and `just clippy`).

## Coding Style

Use standard Rust formatting with `cargo fmt`. Choose concise, descriptive names (`zone_layout`, not `zl`); use `snake_case` for functions and variables, `UpperCamelCase` for types, and `SCREAMING_SNAKE_CASE` for constants. Prefer standard-library methods that express intent directly, such as integer `.div_ceil()` for rounding up.

## Testing

Add focused tests for behavior and edge cases. Keep unit tests in `#[cfg(test)]` modules near implementation and broader workflows in `tests/`. Name tests for the behavior they assert, such as `align_up_rounds_non_multiple_values`. Run `cargo test` and `cargo clippy` before submitting changes when the Rust project is present.

## Commits and Pull Requests

No project history or contribution workflow is present yet. Write commit subjects as short imperative sentences (for example, “Add input validation”). Pull requests should explain the change and its rationale, list relevant checks, and link related issues; include screenshots only for user-visible changes.

## Configuration

Keep secrets out of the repository. Provide safe example configuration with placeholders and document required environment variables when adding configuration.

# Actual project work

Before designing or modifying Syna's retained-mode UI framework, consult `doc/agentic/README.md`, the relevant research and the decisions in `doc/agentic/adr/`. Treat research as exploratory. Inspect existing Syna code and follow `doc/agentic/plan/README.md`. Keep the core independent of the OS and exercise it on the host. Inspect Vesper interfaces and benchmark on target hardware during platform integration. Document significant deviations and their rationale. Prefer incremental milestones, correctness invariants and focused tests. Do not implement the entire proposed architecture without an agreed plan.
