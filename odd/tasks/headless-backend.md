# Build a headless WhatsApp and Telegram backend (#106)

Objective: turn the backend fork into a headless `unichat-backend` executable. Parent: #103. Code lives in the backend repository.
Branches: UniChat `feature/106-0-2-0-build-a-headless-whatsapp-and-tele` (this document); backend `feature/106-headless-backend` from `dev` (`454d905`), worktree `/home/maria/src/unichat-backend-106`.
Delivery: ask-on-risk. Runner (backend): `gofmt -l cmd internal`, `make vet`, `make test`, `make build`.

## Specs

- S1: "Build `unichat-backend` without the terminal interface." "The binary also holds TUI, agent and integration commands (`cmd/tuimessenger/main.go:50-78`), so this removes code." Acceptance: "The backend starts in an empty folder, without a terminal."
- S2: "Disable Slack, Instagram, Messenger and Signal (`internal/config/config.go:34`)." "Only WhatsApp and Telegram stay active." Acceptance: "Only WhatsApp and Telegram are offered."
- S3: "Own data directory (`internal/server/server.go:73-82`), port instead of 8008 (`internal/server/server.go:69`) and unit name (`internal/service/service.go:123`)." Acceptance: "It runs next to TuiMessenger without sharing data, port or service."
- S4 (owner decision, L2): on first start with no password, the backend creates a random one and keeps it in a file of its data folder that only the user can read (0600).

Assumptions: port `28008`, folder `~/.local/share/unichat-backend`, unit `unichat-backend.service`. The Go module path, the Matrix server name `tuimessenger.localhost` and the `com.tuimessenger.*` names stay, so existing data can be migrated and upstream changes merged (decision 0104).

## Tasks

- T1 (S1, S4, inline): headless entry point; remove the terminal interface and what only it used. Status: done (`659f9dc`; password in `b046fff`).
- T2 (S2, inline): only WhatsApp and Telegram. Status: done (`659f9dc`).
- T3 (S3, inline): own folder, port and service. Status: done (`659f9dc`).
- T4 (S1-S4, inline): docs, CI and packaging files match the new executable. Status: done (`659f9dc`).

## Log

- L1 (2026-12-31): "Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #106.
- L2 (2026-12-31): asked how a headless backend gets the client password; the owner answered "La genera él" (random password saved in the data folder, mode 0600, for UniChat to read).
- L3 (2026-12-31): RED observed for S2 and S3 tests and for the missing S4 function, then GREEN. In an empty folder, with no terminal and TuiMessenger on 8008, the backend started on 28008, wrote `client-password` (0600), accepted it, and offered only WhatsApp and Telegram.
- L4 (2026-12-31): independent verifier (security, item 2): no blockers, S1-S4 met on Linux. Fixed its advisories: a removed command (`unichat-backend tui`) now exits 2 instead of starting; clearer ready message; stale comments and `replace` lines; two more S4 tests.
- L5 (2026-12-31): `make vet`, `make test` (11 packages) and `make build` pass on `659f9dc`. RDD is off. Not checked: macOS build of `cmd` and `server` (CI covers it), `service install`, real WhatsApp or Telegram login, gitleaks.
- L6 (2026-12-31): left out: the Telegram device name is still `tuimessenger`; a data folder with its own password has no `client-password` (matters for migration); UniChat still defaults to port 8008.
