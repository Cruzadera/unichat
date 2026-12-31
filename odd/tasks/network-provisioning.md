# Network provisioning calls and their simulation (#111)

Objective: client calls to manage chat networks, simulated in the fake server. Parent: #103. Branch: `feature/111-0-2-0-add-network-provisioning-calls-and`.
Delivery: ask-on-risk. Runner: `cargo test --workspace --locked`, plus `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` in a Fedora 45 container.

## Specs

- S1: "Calls to list networks, connect, cancel and disconnect." "including enabling a network".
- S2: "These calls need a longer wait; the general limit is 30 seconds (`crates/unichat-matrix/src/api.rs:14`)." "A login step that takes longer than 30 seconds is not cut off."
- S3: "Add them to `crates/unichat-core/src/port.rs` and `crates/unichat-matrix/src/api.rs`, following the backend routes (`internal/csapi/server.go:148-158`)".
- S4: "Do not drop the blocking step request: the next step can be lost with `M_BAD_STATE` (backend `internal/app/login.go:131-135`)."
- S5: "Simulate the whole flow in `crates/fake-homeserver`."
- S6: "Tests against the fake server cover QR refresh, expiry, two-step password, cancel and disconnect."

Backend facts (unichat-backend `a0b659a`, the commit the RPM pins), under `/_matrix/client/unstable/com.tuimessenger`, all authenticated:

| Call | Route | Answer |
| --- | --- | --- |
| list | `GET networks` | `{networks:[{name,state,settings,running,setup?,logins?:[{id,name,state,message}],flows?:[{id,name,description}]}]}` |
| enable | `POST networks/{network}/enable` | `{}` once it runs |
| start | `POST networks/{network}/login/{flow}` | `{login_id,step}` |
| step | `POST login/{login_id}/step/{step_id}/{step_type}` | `{login_id,step}`; body is an object of strings, `{}` to wait |
| cancel | `POST login/{login_id}/cancel` | `{}` |
| disconnect | `POST networks/{network}/logout/{account}` | `{}` |

- `step`: `{type, step_id, instructions, display_and_wait?:{type: qr|code|emoji|nothing, data?}, user_input?:{fields:[{type,id,name,description,placeholder?,default_value?,options?,optional?}]}}`; `type` is `display_and_wait`, `user_input`, `cookies` or `complete`.
- A new QR is the same `display_and_wait` step (same `step_id`) with new `data`.
- A login ends by itself after 30 minutes. A step error is final, except an `M_INVALID_PARAM` from the backend's own check of the values, after which the same step can be answered again; one a network returns ends the login. A stale step gives `M_BAD_STATE` (409); an ended login, `M_NOT_FOUND`.
- A step runs on the login's context, not the request's: a dropped request still moves the login on.
- Telegram asks for the two-step password as a `user_input` step, and for a wrong one answers with another such step.

Assumptions:
- `PUT …/settings` and `PUT …/telegram/keys` are inside the cited line range but the issue names neither call, so they are left out.
- No interface here: the window ignores the new events until a sibling issue of #103 builds it.
- Browser-cookie logins are not supported: they end with a failure.

## Tasks

- T1 (S1, S3, S5, S6, inline): list, enable and disconnect networks. Status: done (`c1dab62`).
- T2 (S1-S6, inline): connect by login steps, answer and cancel. Status: done (`e4c1b94`, review fixes `dd3bd46`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #111.
- L2 (2026-12-31): one unit of behavior, so inline with no writer. Risk: item 4 (cancel races with a step in flight) and item 2 (two-step password), so an independent verifier runs. RDD is off. Baseline `cargo test --workspace --locked` passes.
- L3 (2026-12-31): design: the port stays non-blocking, outcomes come as events. `connect` returns an attempt id that every login event carries, so a late event of a cancelled attempt is told apart. The adapter waits on shown steps itself.
- L4 (2026-12-31): RED: T1's 7 tests failed against the refusing port defaults, then T2's 11. GREEN: `cargo test --workspace --locked`, format and clippy pass. The expiry test caught a login that still took answers after `LoginFailed`; fixed. The 31 s test is deliberate: it is the only proof of S2 against the real limit.
- L5 (2026-12-31): ran the adapter against the real backend `a0b659a` built with its test network (`-tags "goolm devdummy"`), all on this computer: list, enable, form, refused value, connected, disconnect (twice), wrong password, cancel, cookies flow and unknown flow behave as the fake says. Not run: a real WhatsApp or Telegram QR.
- L6 (2026-12-31): independent verifier (concurrency and password): S1-S6 met, no blockers, no secret in output. Applied: the fake now expires with 410 `FI.MAU.BRIDGE.LOGIN_TIMED_OUT`, names the unknown network and refuses Telegram without keys like the backend; a test of the field kinds; the port says a network can end a login on refused values. On `dd3bd46`: `cargo test --workspace --locked` 397 passed, 1 ignored; format and clippy pass.
- L7 (2026-12-31): left for the screens that will use this: an event of a cancelled attempt can still arrive (filter by attempt id and reload the networks after cancelling); stopping or signing out leaves the login open on the backend until its own limit, and signing out sends no `LoginFailed`; values sent while a code is shown are ignored; a field's placeholder, default and optional mark are not passed on.
