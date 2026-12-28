# Decision: TuiMessenger operating mode

- Status: Superseded by [0104](0104-own-backend.md). It describes how UniChat behaves until the 0.2.0 backend ships.
- Date: 2026-12-19
- Audit reference: M0 / 02
- Issue: #2

## Context

UniChat will use a separate messaging backend and is evaluating TuiMessenger. Two
operating modes were compared:

1. Attach to the existing, user-started TuiMessenger backend.
2. Run TuiMessenger as a systemd user service.

The existing TuiMessenger installation and its data directory must remain
untouched until separately authorized.

## Decision

Attach to the existing TUI backend for M0. Do not install, enable, start, or
manage a TuiMessenger systemd user service.

### Rationale

- A systemd user service running alongside the interactive TUI could create two
  backend processes on the same data directory, causing competing Matrix sync
  sessions, duplicated encryption state, and database lock contention.
- The currently evaluated TUI is user-started. No documented headless service
  mode or separate profile/data directory has been established for it.
- Attaching as a client keeps the existing installation and data untouched and
  lets UniChat verify its adapter without taking ownership of the backend
  lifecycle.

### Revisit conditions

Reconsider the systemd user service only after TuiMessenger documents a headless
service mode and UniChat can use an isolated profile/data directory, or after
the owner separately authorizes migrating the existing installation.

## Verification plan

All checks are read-only with respect to TuiMessenger until a separate step is
authorized:

1. Record the existing backend process (PID, executable, and arguments) and
   confirm there is exactly one process for the shared data directory. Never
   start, restart, or stop TuiMessenger during verification.
2. Confirm no TuiMessenger systemd user unit is active or enabled. If an existing
   unit is found, record it and do not touch it.
3. Identify the backend data directory from the existing installation or process
   without modifying it.
4. Start only the UniChat client or adapter. If the existing backend is not
   running, fail closed and report it; do not auto-start TuiMessenger or a
   service.
5. Verify the client can attach and read the expected synthetic conversation
   list, then confirm the backend PID is unchanged and no second TuiMessenger
   process was started.
6. Treat concurrent locks, a second process, or unexpected data-directory
   changes as a failed verification and stop the UniChat client.

## Rollback plan

- For this change: revert the decision record commit. It makes no runtime,
  installation, or data changes.
- For a later verification run: stop only the UniChat client/adapter. Leave the
  existing TuiMessenger process and data directory running and untouched.
- If a second TuiMessenger process or user unit was started accidentally, stop
  only that new process or unit, confirm the original backend is still healthy,
  and inspect logs. Restore data from a prior backup only with separate
  authorization.

## Review before real validation (#73, 2026-12-22)

The decision stands: UniChat attaches to a TuiMessenger that the owner has started, and never manages it.

- By default the backend runs inside the interface process (`tuimessenger tui`): closing the TUI stops it.
- The rationale above is wrong in saying no service mode is documented: TuiMessenger's README describes `tuimessenger service install`, a systemd user unit that keeps the backend running with the app closed. UniChat does not install it; validation uses the TUI started normally.
- The verification plan above speaks of a synthetic conversation list. Against the real backend the list is real, so no names, identifiers or content are recorded.
- The rule never to stop TuiMessenger has one exception: the owner authorizes it for a specific step, as for the backup.

## Update: background service (#87, 2026-12-22)

Replaces "do not install or enable a service" above. The owner authorized it, and the backend now runs as the systemd user unit that `tuimessenger service install` writes, on the existing data directory, after a backup of it.

- The concern about two backends on one data directory does not apply: with the unit installed for that directory, the TUI attaches to it instead of starting its own (read in the source of the installed version).
- UniChat still does not install, start or stop the unit. When it cannot reach the backend it says how to start it.
- Observed: the unit is active and enabled, and UniChat connects with no TUI running, also after restarting the computer. Not observed: going back with `service uninstall`.
- Rollback: `tuimessenger service uninstall`.
- Found later: the service is a `tuimessenger` process, so anything that takes such a process for an open TUI is misled. The owner's desktop launcher did, and now looks for `tuimessenger tui`.
