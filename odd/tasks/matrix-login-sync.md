# Matrix login and sync

Objective: a `MessagingBackend` over the Matrix client API that TuiMessenger serves, proven only against a fake server.
Branch: `feat/matrix-login-sync`. Delivery: one pull request per feature, published with `gh` to Cruzadera/unichat only when approved. Runner: `cargo test --workspace --locked`.

## Specs

- **S1** (#8): "Document the mapping, unknown-network behavior, and fixture evidence." Use synthetic fixtures; keep backend-specific metadata out of the domain model.
- **S2** (#11): "A synthetic integration test verifies login/session handling and the token is not written to ordinary configuration or logs." "Use a UniChat-specific client login and device. Keep the token in the system secret store; do not read bridge databases or reuse an existing device token."
- **S3** (#12): "Synthetic responses verify successful sync, retry behavior, and cancellation without a real bridge account." "Add a cancellable long-poll sync loop, reconnection, and backoff in the adapter."
- **S4** (#13): "The suite validates supported request and response shapes without accessing real conversations or running a real bridge."

Out of scope: a login screen, using the adapter from the window (#14), unread counts (#16), history paging (#19), media download (#31), and any access to the real TuiMessenger installation.

## Tasks

- [x] T1 (S2): core additions (`Secret`, `SecretStore`, signed-out state, failed sends) and the Secret Service store. Route: inline.
- [x] T2 (S1, S2, S3, S4): Matrix login, room mapping, sync loop, sending, and contract tests. Route: inline.

## Log

- **L1** (2026-12-22), original request verbatim: "ya he mergeado, continua", accepting the proposal "¿Sigo con el adaptador Matrix (#11 a #13: login y sincronización contra un servidor falso) en una rama nueva que parta de esta?"
- **L2**: TuiMessenger serves a subset of the Matrix client API on `127.0.0.1:8008` without TLS, and its bridged rooms are not end-to-end encrypted. Hence a small HTTP client instead of `matrix-sdk`, limited to loopback addresses. Its source (AGPL-3.0) was read for protocol facts only; nothing was copied.
- **L3**: T1 checked against a real, disposable GNOME Keyring. The first run failed ("Connection support is lacking") because the blocking API needs the `rt-default` runtime; fixed and passing.
- **L4**: T2 RED 21 of 21 contract tests failing on an empty skeleton, then GREEN together with 7 room mapping tests.
- **L5**: Risk: items 2 (credentials) and 4 (concurrency), so T2 gets an independent verifier.
- **L6**: The independent verifier found S1-S4 met and one blocker: texts pending when the session was revoked vanished without `SendFailed`. Fixed, together with events delivered after the sink stopped the backend, a password echoed from a rejected address, and `null` collections failing a sync. Each has a regression test that failed first.
- **L7**: Known limits, left to their issues: gaps after a limited sync (#19), previews after edits and deletions (#22), stickers (#33). A new conversation's first message is not announced when it is older than the newest message elsewhere.
- **L8**: Recheck with the verifier's own probes: 9 of 10 pass. The other expects a second, simultaneous `stop()` to wait for the event being delivered; the port now documents that it does not, because waiting could deadlock with the sink. 24 contract tests, 96 repeated runs without a failure.
