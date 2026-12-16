# Render isolation and transactional extraction

Bevy's main/render world split and extraction schedule inspire this design. Unlike a synchronisation phase that temporarily accesses both worlds, keep render state permanently owned by the render thread. UI sends immutable incremental transactions. Renderer may use specialised SoA stores rather than ECS. Composition is another independent owner, across IPC.

![Transaction pipeline](illustrations/transactions.svg)

```mermaid
sequenceDiagram
  participant U as UI world
  participant R as Render world
  participant C as Compositor
  U->>R: Commit epoch 41 (ordered delta)
  par UI processes next event
    U->>U: Resolve epoch 42
  and Render previous epoch
    R->>R: Apply 41, prepare and submit
    R->>C: Surface + acquire fence
  end
  R-->>U: Applied 41 / queue credit
  U->>R: Commit epoch 42
  C-->>R: Presented / release fence
```

```rust
struct SceneDelta {
    epoch: u64, 
    changes: Vec<RenderOp> 
}

enum RenderOp {
    Create(VisualId), Destroy(VisualId),
    Reparent(VisualId, Option<VisualId>),
    SetTransform(VisualId, Affine2D),
    SetGeometry(VisualId, GeometryId),
    SetMaterial(VisualId, MaterialId),
    SetClip(VisualId, ClipId), SetOpacity(VisualId, f32),
}
```

Visual IDs are stable and separate from UI entity IDs; one widget may produce zero or many visuals. Add explicit sibling order, resource creation/release and immutable payload ownership to actual protocol. Validate whole transaction or reject without partial publication. Track base epoch and recovery snapshot; no silent dropped deltas. Distinguish applied, submitted, presented and GPU-retired epochs. Resources remain alive until all relevant GPU/compositor fences permit reuse. No shared mutable ECS; immutable ref-counted payloads are acceptable within a process.

Bound queue by bytes and transactions. Backpressure must not block input indefinitely: accumulate a pending coalesced journal or regenerate snapshot against acknowledged base; define credit/wakeup and memory limit. Coalesce consecutive property writes only when no intervening operation observes them. Preserve structural order, animation commands and lifetime operations. Record/replay transactions for debugging. Test stalled renderer and recovery.

Renderer stores rects, glyph runs, images, paths, spatial/clip trees and resource registry. Preserve painter order and clip/blend semantics during batching. Damage includes old and new bounds, filter expansion and occlusion changes; tile caching optional. Initial VideoCore backend should avoid assuming compute features; GPU service handles independent clients. Compositor may use HVS planes, direct scanout or GPU composition. Flatland-style embedding tokens and fences are inspiration, not existing Vesper API.

Animation ownership: layout-changing animation in UI; paint/transform/opacity or cached scrolling in renderer when safe; window movement/fade/workspace transitions in compositor. Model vs presentation state and hit testing must be defined. Render/compositor animation can continue while UI is blocked.
