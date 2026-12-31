# Migrate from TuiMessenger on request (#110)

Objective: move an existing TuiMessenger installation to UniChat's backend, only when asked. Parent: #103. Branch: `feature/110-0-2-0-migrate-from-tuimessenger-on-reque`.
Delivery: ask-on-risk. Runner: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `scripts/test-secret-store.sh`.

## Specs

- S1: "Offers moving an existing TuiMessenger installation to UniChat's backend." "Nothing is migrated without the user's request."
- S2: "A backup exists before any change." "Migrate only on request, with a previous copy."
- S3: "The old service is stopped before the new one uses the sessions." "**Two backends must never use the same session at once, not even from a copy of the folder.**"
- S4: "Stop the TuiMessenger service, copy the data and verify the result."
- S5: "A failed migration leaves the original installation usable."
- S6: "Build on the existing profile import (`crates/unichat-store/src/tuimessenger.rs`, `crates/unichat-app/src/import.rs:19`)."

Design (from the backend's code):
- Both backends share the layout: `store.db`, one folder per network, `media/`, `config.yaml`, and a `flock` on `backend.lock`.
- Disabling `tuimessenger.service` is not enough: `tuimessenger tui` starts an installed unit even when disabled, on the old folder. So the old folder is moved out of its path.
- Order: stop and lock the old one; copy to a staging folder and compare every byte; stop the packaged backend and set its folder aside; disable the old service and rename its folder to the backup; only then put the copy in place, set a password and start. At no moment do both backend paths hold the sessions.

Assumptions:
- "A backup exists before any change": the old data is never written to. The new backend works on a copy, and the untouched original stays under another name.
- Offered in Settings, in the TuiMessenger card, only with the packaged backend installed and a TuiMessenger data folder.
- Only WhatsApp and Telegram accounts move; `unichat-backend` has no others.

## Tasks

- T1 (S2, S4, inline): copy a data folder, compare it, lock it (`unichat-store`). Status: done (`36ad65a`).
- T2 (S3, S5, inline): systemd unit operations and the migration with its rollback. Status: done (`1c690cf`).
- T3 (S1, S5, S6, inline): Settings card, confirmation and window flow. Status: done (`1c690cf`).
- T4 (S1-S5, inline): docs, changelog and an end-to-end run in a container. Status: done (`1c690cf`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #110.
- L2 (2026-12-31): one unit of behavior, so inline with no writer. Risk: items 1 and 2 (chat sessions and data, password), so an independent verifier runs. The user's own TuiMessenger is never touched: tests use temporary folders and fakes.
- L3 (2026-12-31): RED, then GREEN: the folder copy and lock tests, and eight window tests against stubs; one more for a folder TuiMessenger recreates during a failed move. `cargo test --locked --workspace` passes; `cargo fmt` and `cargo clippy -D warnings` pass in a Fedora 45 container (the host has neither).
- L4 (2026-12-31): the RPM built from a scratch snapshot, in a throwaway systemd container with no network, a real keyring and Xvfb; TuiMessenger installed with the owner's binary and `service install`, on empty data, with Slack and Instagram in its `config.yaml`. Observed: a backend that does not start leaves the old service enabled and active and the same files in place; a successful move leaves it disabled and inactive, the folder renamed, and `unichat-backend` answering on the copy, skipping Slack and Instagram.
- L5 (2026-12-31): independent verifier (items 1 and 2): S1-S6 met, no blockers. Fixed from its advisories, RED first: a failed move deleted a copy the new backend may have used (now `unichat-backend.failed-<time>`); the move was offered again once TuiMessenger made a new empty folder (now not while the backup is there); a data folder that could not come back stopped UniChat's from coming back; the README steps to go back nested the backup into a recreated folder. Left: a kill or power loss mid-move is recovered by hand (README), and a retry after one between turning the service off and renaming records it as off; old chats of other networks are probably still listed, without badge; a broken link in the data stops the move without naming it; parent folders are not fsynced after the renames.
- L6 (2026-12-31): the verifier's recheck found one blocker in the new README steps (a move cut short during the copy would have set the real data aside), fixed and rechecked; no code regressions. On `1c690cf`: `cargo test --locked --workspace` (219 app tests), format, clippy and `scripts/test-secret-store.sh` pass, `36ad65a` passes its tests on its own, and the run of L4 repeats with the RPM built from that commit; opening the old service afterwards starts it on an empty folder and the move is not offered. RDD is off. Not checked: real accounts with chats and history, a real desktop session on KDE, a non-default `-data` in the unit, the release workflow on GitHub.
