# Manage connected accounts in Settings (#113)

Objective: see and disconnect chat accounts, and use one's own Telegram keys. Parent: #103. Branch: `feature/113-0-2-0-manage-connected-accounts-in-setti`, from `327842e`.
Delivery: single-pr. Runner: `cargo test --workspace --locked`, plus `cargo fmt --all --check` and `cargo clippy --workspace --all-targets --locked -- -D warnings` in a Fedora 45 container.

## Specs

- S1: "\"Connected accounts\" in Settings, with status and the option to disconnect."
- S2: "A user's own Telegram keys live in advanced options."
- S3: "Each network shows its status and can be disconnected."
- S4: "Own Telegram keys can be set under advanced options and take priority."

Assumptions:
- The "Connected accounts" card replaces the "Chat networks" card and keeps its "Connect…" button.
- Disconnecting asks for confirmation first. Conversations already received stay, as the backend does not remove them on logout.
- The backend saves the keys (`PUT …/networks/telegram/keys`), gives them priority over its build's and reads them only when it starts, so UniChat restarts the backend it manages. With any other backend it asks the owner to restart it.
- Saved keys cannot be read back or removed from UniChat: the backend has no call for either.

## Tasks

- T1 (S1, S3, inline): connected accounts with status and disconnect. Status: done (`06dcb22`).
- T2 (S2, S4, inline): own Telegram keys under advanced options, and the restart. Status: done (`0fd253b`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #113.
- L2 (2026-12-31): one screen and shared files, so inline with no writer. Risk: item 2 (Telegram app keys), item 1 (disconnecting ends a network session) and item 5 (restarting the user service), so an independent verifier runs.
- L3 (2026-12-31): T1 RED: the 4 new window tests failed for want of the card. GREEN: they and the 15 older ones pass; `cargo test --workspace --locked`, format and clippy pass.
- L4 (2026-12-31): T2 RED: 2 adapter tests and 7 window tests failed for want of the keys call and form. GREEN with `cargo test --workspace --locked` (425 passed before the last layout change), format and clippy. The real backend (`a0b659a`, offline, temporary data) took the keys from the adapter, kept Telegram at "needs keys" until restarted, then ran it; the sync reconnected by itself and a wrong disconnection was refused with its message. A screenshot under Xvfb showed fields with the card's colour, invisible: they now sit on a darker panel.
- L5 (2026-12-31): independent verifier on `0fd253b` (keys, disconnect, restart): S1-S4 met, no key leak, no wrong-account disconnection. One low blocker, the refused-disconnection message that never went away, fixed with a test that failed first; so was what the same fix needed, a restart failing out of sight, and the failed restart now says to open UniChat again. Logging out now takes the restart lock (no test: a race). `cargo test --workspace --locked` passes (427), format and clippy pass.
- L6 (2026-12-31): left open. No real network or account was tried: disconnecting and using own keys are unchecked against Telegram and WhatsApp. Key priority comes from the backend (`internal/config/config.go`), read, not run here. Quitting while the backend restarts can leave it stopped until UniChat is opened again; "Connect…" stays enabled during a restart.
