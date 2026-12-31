# Make the backend configurable from UniChat (#107)

Objective: let UniChat configure `unichat-backend` without a terminal. Parent: #103. Code lives in the backend repository.
Branches: UniChat `feature/107-0-2-0-make-the-backend-configurable-from` (this document); backend `feature/107-configurable-backend` from `dev` (`18179b7`), worktree `/home/maria/src/unichat-backend-107`.
Delivery: ask-on-risk. Runner (backend): `gofmt -l cmd internal`, `make vet`, `make test`, `make build`.

## Specs

- S1: "UniChat can create the local password"; "A password can be set with no terminal." `SetPassword` needs 8 characters.
- S2: "Telegram keys are added at build time, without storing them in the repository." "A build without user keys can start a Telegram login; user keys win when present." "No key is committed." Built-in keys also count in the key check.
- S3: "Telegram lists the device as \"UniChat\"."
- S4: "`/versions` reports the version and pinned-messages support."
- S5: "UniChat can log in to a backend started in an empty folder."

Assumptions: the flag `-password-stdin` sets the password and exits, leaving `-set-password` as it is; `/versions` adds `com.tuimessenger.server` (name, version) and the feature `com.tuimessenger.pinned`, following the names kept by decision 0104.

## Tasks

- T1 (S1, inline): `-password-stdin`. Status: done (`3851f19`).
- T2 (S2, inline): built-in Telegram keys. Status: done (`3851f19`).
- T3 (S3, inline): device name. Status: done (`3851f19`).
- T4 (S4, inline): version and pins in `/versions`. Status: done (`3851f19`).
- T5 (S5, inline): docs and live check with UniChat's client. Status: done (`3851f19`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #107.
- L2 (2026-12-31): RED observed for S1-S4, then GREEN. `/versions` has no standard server version field (MSC4383 is still open), hence the `com.tuimessenger.server` name.
- L3 (2026-12-31): live on empty folders with no terminal: UniChat's Rust client logged in and synced; after `-password-stdin` only the new password worked; a build with made-up keys offered the Telegram flows and one without asked for keys.
- L4 (2026-12-31): independent verifier (security, item 2): S1-S5 met. Blocker: `-password-stdin` ignored `-listen` and `-allow-remote`; fixed with a test (RED, then GREEN). Left as before this change: a new password keeps open sessions, and the 8-character minimum counts bytes.
- L5 (2026-12-31): `gofmt`, `make vet`, `make test`, `make build` and gitleaks 8.30.1 on `3851f19` pass. RDD is off. Not checked: real Telegram or WhatsApp login, the device list in Telegram, macOS (CI covers it).
- L6 (2026-12-31): before a release ships UniChat's Telegram keys, the two conflicts with Telegram's terms in decision 0104 must be resolved or accepted.
