# Decision: a small HTTP client instead of matrix-sdk

- Status: Accepted
- Date: 2026-12-22
- Issues: #11, #12, #13

## Context

TuiMessenger serves part of the Matrix client API on `127.0.0.1:8008`, without TLS. Its bridged rooms are not end-to-end encrypted between client and backend.

## Decision

`unichat-matrix` calls the few endpoints it needs with `reqwest` on a Tokio thread of its own. It does not use `matrix-sdk`, whose encryption and storage would add weight without a use here.

Consequences:

- Only `http` addresses of this computer are accepted, also when a stored session is restored. The client follows no redirect and uses no proxy, so the token and messages stay on this computer.
- Every login creates a new device. The session is meant for the system's secret storage and is redacted from debug output.
- Encrypted rooms and remote homeservers are not supported. Supporting either means revisiting this decision.
