# Start and supervise the backend from UniChat (#109)

Objective: UniChat starts and supervises its backend. Parent: #103. Branch: `feature/109-0-2-0-start-and-supervise-the-backend-fr`.
Delivery: ask-on-risk. Runner: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `scripts/test-secret-store.sh`.

## Specs

- S1: "Start the service when UniChat is opened for the first time." "Start and restart the user unit from the app (`zbus` is already a dependency)."
- S2: "Create the local password automatically and keep the session in the keyring." "Add a keyring item for the password."
- S3: "Restart the backend after an update." "The backend is restarted after an update."
- S4: "Warn if the backend does not start or its version is not compatible." "Check `/versions` for compatibility." "A failed or incompatible backend shows a warning."
- S5: "Replace the TuiMessenger assumptions: default address `:8008` (`crates/unichat-app/src/login.rs:11-12`) and the offline text (`crates/unichat-app/src/app.rs:618`)."
- S6: "On a clean Fedora, installing the RPM and opening UniChat is enough to reach the connection screen."

Assumptions:
- "The connection screen" is the window UniChat shows once connected to the backend, reached with no terminal and no login form. Connecting accounts by QR belongs to a sibling issue of #103.
- The unit is started, not enabled: nothing asks for it to run at login.
- UniChat creates the password and sets it with `unichat-backend -password-stdin` (#107), so it is kept only in the keyring. A password set by hand is replaced the next time UniChat has to log in.
- Compatible means `/versions` names `unichat-backend` and announces `com.tuimessenger.pinned`.
- After an explicit log out, or when a session of another backend ends, UniChat does not log in again by itself; the login form offers it.
- Without the unit (AppImage, checkout), UniChat behaves as before, apart from the default address.

## Tasks

- T1 (S4, inline): read `/versions`. Status: done (`0f6a5c2`).
- T2 (S2, inline): keyring item for the password. Status: done (`c7c56c4`).
- T3 (S1-S4, inline): start, restart and log in to the packaged backend. Status: done (`792124d`).
- T4 (S4, S5, inline): login form, offline text and warnings. Status: done (`792124d`).
- T5 (S6, inline): docs, changelog and a check on a clean Fedora. Status: done (`792124d`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #109.
- L2 (2026-12-31): one unit of behavior, so inline with no writer. Risk: item 2 (password and keyring), so an independent verifier runs.
- L3 (2026-12-31): RED: 11 of the new window tests failed with the supervision stubbed. GREEN: `cargo test --locked --workspace` passes; `cargo fmt` and `cargo clippy -D warnings` pass in a Fedora 45 container (the host has neither); `scripts/test-secret-store.sh` passes. `an_unreachable_backend_says_how_to_start_it` now expects the new command.
- L4 (2026-12-31): the RPM built from a scratch snapshot in a Fedora 45 container, installed in a throwaway systemd container with a real keyring and Xvfb. Observed: the service installs disabled and inactive; opening UniChat reaches the conversations with no form, two keyring items and no `client-password` file; `unichat-backend version` and `/versions` agree (`a0b659a`); a second opening keeps the same process; a stopped service is started; a package upgrade restarts it; a mismatched installed version makes UniChat restart it; a failing `ExecStart` and a masked unit show a warning and the offline view. A doubled period in the masked warning was fixed afterwards.
- L5 (2026-12-31): independent verifier (security, item 2): S1-S5 met; S6 not verifiable by it, it rests on L4. Blocker: a typed password survived "Connect to UniChat's backend"; fixed with a test (RED, then GREEN). Applied advisories: a TuiMessenger session that ends no longer moves UniChat to the packaged backend (RED, then GREEN), decision 0104 updated, three more regression tests. Left: another user's `unichat-backend` on 28008 gets a kept password once; a different `XDG_DATA_HOME` or `-data` in the unit would make logins fail; the D-Bus and program calls have no timeout.
- L6 (2026-12-31): rechecked by the verifier: both fixes hold, no new blockers. On `792124d`: `cargo test --locked --workspace`, format, clippy and `scripts/test-secret-store.sh` pass, `0f6a5c2` and `c7c56c4` pass their tests on their own, and the end-to-end run of L4 repeats with the RPM built from that commit, the masked warning now with one period. RDD is off. Not checked: a real desktop session on KDE, KWallet, the release workflow on GitHub.
