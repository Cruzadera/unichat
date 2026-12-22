# Reply and react (#59)

Branch `feat/reply-and-react`, one pull request with automerge. Runner: `cargo test --workspace --locked`.

## Specs

- S1. Issue: "Send replies and reactions from the window, following ZapFast: reply to a message with a quote above the composer, add a reaction to a message, and remove one's own reaction." Editing and deleting are not part of it.
- S2. Done when "Synthetic tests show that a sent reply names its original, that a reaction is sent and removed, and that a failed request is not lost silently."
- S3. Reply, as ZapFast: from the message's menu, the button beside the bubble, or a double click on the bubble. The quote above the composer can be dismissed (button or Escape) and belongs to its conversation.
- S4. React, as ZapFast: from the menu or the button beside the bubble, six quick emoji (👍 ❤️ 😂 😮 😢 🙏) and the full picker. One's own is marked; choosing it removes it, choosing another replaces it.
- S5. A failed reply keeps its target when sent again; a failed reaction is reported.
- S6. Deleted messages offer neither.

Backend facts: replies and `m.reaction` go through `PUT send/{type}/{txn}`, removal through `PUT redact/{event}/{txn}`; the server returns them by sync.

## Tasks

- [x] T1. Port and Matrix adapter (S1, S2, S5). Inline.
- [x] T2. Window (S3-S6). Inline.

## Log

- L1. "si, crea el issue para responder y reaccionar desde UniChat", then "si" to starting it.
