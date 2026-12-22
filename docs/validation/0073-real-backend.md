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

Authorized on 2026-12-22. Release build of `main`, read receipts and typing notices off, nothing sent. The owner typed the password. Results are partial.

| Check | Result |
| --- | --- |
| Log in as a separate device, list, history and pictures | Work (seen by the owner) |
| Backend closed and reopened | UniChat stayed open and reconnected by itself, 23 s including the backend's start |
| UniChat restarted | The stored session was used; no login |
| CPU at idle | 0 % over 30 s; about 15 % in the first half minute after logging in |
| Memory, UniChat | RSS 139 MB, PSS 102 MB |
| Memory, backend with its TUI | RSS 133 MB, PSS 130 MB (plus its terminal window: PSS 48 MB) |

The memory figures are one sample with a real account, not the comparison of #39.

Found: the app icon is missing and the composer is misaligned (#81).

Checked later that day, as reported by the owner: opening attachments, loading older history, and notifications and the tray with real messages all work.

## Stage 3: writing

Authorized on 2026-12-22 for one WhatsApp chat of the owner's. The owner performed each step in UniChat and checked it on the phone; all passed, as reported by the owner.

| Check | Result |
| --- | --- |
| Send text with an emoji | Works |
| Reply to a message | Works |
| React, then remove the reaction | Works |
| Attach an image and a PDF | Works |
| A message sent from the phone appears by itself | Works |

Writing to Telegram, and marking as unread, were not tried.
