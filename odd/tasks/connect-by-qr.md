# Connect Telegram and WhatsApp by QR (#112)

Objective: connect both chat networks from the window. Parent: #103. Branch: `feature/112-0-2-0-connect-telegram-and-whatsapp-by-q`.
Delivery: single-pr. Runner: `cargo test --workspace --locked`, plus `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` in a Fedora 45 container.

## Specs

- S1: "Welcome screen and QR connection for Telegram and WhatsApp."
- S2: "Telegram flow: choose Telegram on the welcome screen; scan the QR from Settings → Devices on the phone; type the two-step verification password if enabled; see chats load and \"UniChat\" among the devices."
- S3: "WhatsApp uses the same screen."
- S4: "States: waiting, expired, password, connected and error."
- S5: "Phone and code as an alternative to the QR."
- S6: "Draw the QR in the window and renew it when the backend sends another (needs a QR crate)."
- S7: "Enable Telegram from the screen: it is off until it has keys and is turned on" (backend `internal/app/networks.go:52-79`).
- S8: "A person connects both networks without a terminal or my.telegram.org." "Sessions stay active after restarting the computer." "QR, two-step password and message sending are tested with a real account."

Assumptions:
- UniChat's Telegram keys come from the backend build (decision 0104). A build without them says so on the screen; a form for the owner's own keys is not built.
- The welcome screen shows by itself once per run, when the backend has networks, no account and no conversations. Settings opens it at any time.
- Only WhatsApp and Telegram are offered. Disconnecting is not part of this issue.
- The welcome screen says that UniChat is unofficial and uses the Telegram API (term 2.2 in decision 0104).

## Tasks

- T1 (S4, inline): tell an expired login apart from a failed one. Status: done (`c8db82a`).
- T2 (S1-S4, S6, S7, inline): welcome screen, QR, two-step password, states and turning a network on. Status: done (`21ec7cc`).
- T3 (S5, inline): phone and code. Status: done (`21ec7cc`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #112.
- L2 (2026-12-31): one unit of behavior, so inline with no writer. Risk: item 2 (two-step password, login codes) and item 4 (events of a cancelled login), so an independent verifier runs. RDD is off.
- L3 (2026-12-31): design: the screen takes the whole window and lives in `crates/unichat-app/src/connect.rs`. Each try starts from a fresh list of networks, so it turns on one that is off. A login that ran out of time is its own event, `LoginExpired`. The welcome also points a TuiMessenger owner to the move, because a later move replaces what was connected here.
- L4 (2026-12-31): RED: the expiry test failed with `LoginFailed`; 11 window tests failed against an empty screen; the TuiMessenger line's test failed without it. GREEN: `cargo test --workspace --locked` passes, the QR on screen decoded with `rqrr`; format and clippy pass in a Fedora 45 container. Settings grew, so two older test helpers now press buttons below the window. Seen under Xvfb against the fake server: settings, welcome, QR and phone screens. Not run: any real network or account.
- L5 (2026-12-31): the owner: "Cuando termines la implementacion, y se haga push y MR, necesito que compiles mi actual version de mi ordenador con esta ultima." To do after delivery: build release on this computer.
- L6 (2026-12-31): independent verifier (two-step password, cancelled logins): S1-S7 met against the fake server, S8 unmet, no blockers, no secret logged. Fixed, each with a test that failed first: a phone login code stayed on screen while checked; a login that finished just as it was left did not reload the networks; a failed first load left Settings without "Connect…". Its probes replaced an undo test that could not fail.
- L7 (2026-12-31): on `21ec7cc`: `cargo test --workspace --locked` passes (236 window and app tests), format and clippy pass; `c8db82a` passes its tests on its own.
- L8 (2026-12-31): left open. S8: release builds carry no Telegram keys (`docs/releasing.md`) until the terms conflicts of decision 0104 are settled; no real account or restart was tried. Not fixed: a two-step password typed after Telegram's limit would likely show the backend's error instead of the expired screen (read, not run); quitting mid-login leaves the login to end on the backend by itself. The pull request says `Refs #112`, so merging does not close the issue.
