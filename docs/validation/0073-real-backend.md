# Validation against the real backend

- Issue: #73. Each stage needs its own authorization.

## Stage 1: preparation (2026-12-22)

Done:

- Closed TuiMessenger, with the owner's authorization, and checked that no process held its data directory.
- Copied `~/.local/share/tuimessenger` to `~/Backups/tuimessenger-<date>`, readable only by the owner. File count and checksums matched the source.

The copy holds session and encryption keys. Delete it once the validation is over, and never add it to a repository or a synchronized folder. Settings (`~/.config/tuimessenger`) and logs (`~/.local/state/tuimessenger`) were not copied: UniChat has no access to either.

### Rolling back

Only if the backend's data is damaged:

1. Close TuiMessenger and UniChat.
2. Move the damaged directory aside; do not delete it.
3. `cp -a ~/Backups/tuimessenger-<date> ~/.local/share/tuimessenger`
4. Start TuiMessenger. If UniChat's device is still listed, remove it.

Restoring goes back to the moment of the copy: what the backend learned afterwards is fetched again only as far as the networks provide it, and encryption state that changed since may no longer match. Back up again if much time passes before stage 2.

## Stage 2: reading

Not authorized yet. It needs TuiMessenger open, started by the owner.

## Stage 3: writing

Not authorized yet.
