# Mention people with @ in the composer (#120)

Branch `feature/120-mention-people-with-in-the-composer`, one PR to `main`. Runner: `cargo test --workspace`. Reference: ZapFast (UI).

## Specs

- S1: "Typing `@` in a group opens a list of its members, filtered as you type by name or phone number."
- S2: "The keyboard (arrows, Enter, Tab, Escape) and the mouse select or dismiss it."
- S3: "The chosen member is shown by name in the composer and in the sent message."
- S4: "The person is mentioned on the other network, so they get the usual mention notification there." "A mention sent to a WhatsApp group arrives as a real mention, not as plain text." "The same works in a Telegram group, including members without a username."
- S5: "Received mentions show the name, highlighted, instead of a raw identifier."
- S6: "Editing or deleting the text of a mention leaves no hidden mention behind."
- S7: "Replies and edits keep their mentions."
- S8: "An `@` that is not a mention (an email address, for example) is sent as plain text."
- S9: "Synthetic cases cover the member filter and the content sent."
- S10: "Report where a bridge cannot support a behaviour."

Assumptions: UniChat cannot send edits, so S7 covers replies, captions, resends and received edits. Phone search works for WhatsApp only.

## Tasks

- T1 (S1, S4, S7, S9): members and mentions in core and Matrix, done, inline, 088749f.
- T2 (S1, S2, S3, S6, S8, S9): member list in the composer, done, inline, 088749f.
- T3 (S3, S5): highlighted mentions and synthetic mode, done, inline, 088749f.
- T4 (S10): CHANGELOG, README, limits, done, inline, 088749f.

## Log

- L1 (user): `/issue-dev 120`.
- L2: TuiMessenger is its own homeserver with mautrix-whatsapp and mautrix-telegram v0.2611.0. Both turn a matrix.to user link in `formatted_body` into a native mention (read in source, not tried live). Incoming WhatsApp mentions are matrix.to links with the display name.
- L3: decision: a mention is tracked as a range that follows the edits and is dropped when its text changes; matching `@Name` at send time would send hidden mentions.
- L4: RED seen for core mentions (unresolved imports); GREEN `cargo test --workspace --locked`: 303 passed, 0 failed. `clippy -D warnings` and `fmt --check` clean (1.100.1; CI pins 1.98).
- L5: not verified: the window on a real desktop, and a mention reaching WhatsApp or Telegram. No member pictures in the list, unlike ZapFast.
- L6: Risk: none.
