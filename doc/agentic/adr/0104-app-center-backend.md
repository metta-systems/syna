# 0104 — App Center backend selection

Accepted 2026-12-25 for [phase 47](../plan/47-app-center.md).
Extends [ADR 0078](0078-flutter-crates.md).

The user chose live package services for ordinary Linux launches once the
backend is available. Tests and smoke runs always use mock providers, even
on Ubuntu with working package services. Preserve the portable fixture path
for other hosts.

Keeping fixtures as the Linux default would require opting in to exercise
real package workflows. Selecting live services for every Linux invocation
would make smoke tests depend on local state and service availability.

Check backend selection independently of service discovery. Test unavailable
services explicitly and keep package changes in disposable integration runs.
See [ADR 0106](0106-app-center-services.md) for client selection and ownership.
