# Phase 10 — Reusable widgets

[Roadmap](README.md) · [Input dispatch](09-input-dispatch.md) · [Bindings](../adr/0009-reactive-bindings.md)

**Goal** — Build the counter from a label, buttons and a container through the public UI API.

## Implementation steps

1. Define how widgets create and update retained entities. Start with the existing label and a simple column using current layout behaviour. Preserve entity identity across value changes.
2. Add a button with content, an accessible name, a focus target and a single activation action. Specify transitions for hover, press, release, cancellation, keyboard activation and disabled state.
3. Resolve normal, focused, hovered, pressed and disabled styles through typed properties. Expose semantic role, name, state and available actions alongside visual output.
4. Compose an app with an increment button, a reset button and a bound count label. Disable reset at zero. Keep application state in signals and host-specific operations in the window driver.
5. Remove a widget subtree and verify that its bindings, input state and visuals are released through their existing owners.

## Acceptance and measurements

- [ ] Pointer and keyboard activation each produce one action. Dragging out and releasing, cancellation and disabled controls produce none.
- [ ] Inspect focus indication and semantic state before and after reset. Changing the count preserves focus and unrelated widget identity.
- [ ] Run the example through both renderers. Record changed entities, passes and visual operations per interaction. The app creates no scene transactions itself.

**Decisions before implementation** — Choose the widget construction API, package boundary, action delivery, accessibility representation and style precedence.
