# 0063 — Window-local dispatch and typed messaging

Accepted 2026-12-19 · [Phase 32.5](../plan/32.5-portable-host.md) · [Services](0062-host-services.md)

**1C-A.** Follow the [BeOS research](../../research/02-framework-deep-dive.md#location-transparent-messaging). Keep [typed messaging](../../../crates/syna-messaging/src/lib.rs) independent of UI, window handles and thread creation. A looper owns a bounded FIFO. A cloneable messenger addresses it without keeping the owner alive. Failed sends return the payload on overflow or disconnection. Handlers run serially and self-posts wait for another turn.

Each [portable window](../../../crates/syna-host/src/lib.rs) owns application state and a looper. Native input enters on the owning scheduler. Workers post typed results through the messenger. ECS mutations, commands and component routing stay with the owner. The host supplies a wake callback and decides when to dispatch. A blocking application-owned loop would constrain compositor integration. Direct callbacks alone would leave worker completion routing to each application.

Start with 256 queued messages and 32 per turn. These are implementation defaults. Measure latency and throughput under load before tuning. Winit drains one batch before its frame check. Headless scripts advance explicitly. Neither policy assigns a thread per window or guarantees preemption of a long handler.

The first winit runner manages one application window and an optional inspector. The portable contract allows independently scheduled windows. Multiple application windows, cross-process transport, serialization and a Metta or Baldr scheduler remain future work.
