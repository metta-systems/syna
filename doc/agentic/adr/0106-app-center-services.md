# 0106 — Keep Ubuntu package clients in App Center

Accepted 2026-12-25 for [phase 47](../plan/47-app-center.md).
Extends [backend selection](0104-app-center-backend.md) and
[reference selection](0105-app-center-reference.md).

The user wants a standalone, fully functional Ubuntu application to exercise
Syna end to end. Keep the package clients and workflow policy inside
[App Center](../../../examples/app-center). Fix reusable framework limitations
in Syna with regression tests when the application exposes them. Moving Ubuntu
package policy into the host would couple every Linux application to the store.

[Linux queries](../../../examples/app-center/src/linux.rs) use snapd-rs-artie
and packagekit-zbus. AppStream supplies application metadata. Local tools
inspect package files, the installed Deb database and applicable drivers.
Review the Snap client's GPL-3.0 license when packaging the application.

The [model](../../../examples/app-center/src/model.rs) distinguishes Snap and
Deb identities even if the package names coincide. Workers send owned results
through the window mailbox. The [handler](../../../examples/app-center/src/backend.rs)
applies current replies to providers on the UI thread, so slow package
services cannot block input or replace a newer query. Keep successful results
visible when another source fails. Test reordering, retry, focus restoration
and service failures with injected replies. Use separate opt-in Ubuntu checks
for live reads and a disposable environment for transactions.
