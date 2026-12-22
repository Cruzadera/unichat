# Replies, edits, and reactions (#22)

Branch `feat/replies-edits-reactions`, one pull request with automerge. Runner: `cargo test --workspace --locked`.

## Specs

- S1. Issue: "Represent and render replies, edits, and Matrix annotation reactions through the application model." Done when "Synthetic event sequences verify reply association, edit replacement, and reaction updates."
- S2. User: "todo lo que sea interfaz de usuario tienes que tener zapfast no tuimessenger".
- S3. Reply, as ZapFast: a quoted block above the text with the sender ("You" for the owner) and a one-line preview; clicking it scrolls to the original when loaded.
- S4. Edit: the newest edit by the original sender replaces the text; "edited" beside the time.
- S5. Reactions: one pill under the bubble with up to three distinct emoji and the total; accent border when the owner reacted; hovering lists "emoji: names".
- S6. Removal: a removed reaction or edit is undone; a deleted message reads "This message was deleted".
- S7. The chat list preview follows an edit or deletion of the latest message.
- Out of scope: sending replies, edits, or reactions (no issue asks for it).

Backend facts: relations and redactions are separate events, originals are not rewritten, nothing is bundled, and `GET rooms/{room}/event/{event}` returns one event.

## Tasks

- [x] T1. Core: model and timeline apply changes in any arrival order (S3-S6). Inline.
- [x] T2. Matrix adapter: parse relations from sync and history, keep the preview right (S3-S7). Inline.
- [x] T3. Window: quote, "edited", reaction pill, deleted bubble (S2-S6). Inline.

## Log

- L1. "si sigue con ese" (#22, after "El siguiente candidato es el #22: respuestas, ediciones y reacciones").
- L2. Verification: a fetched original can be deleted or edited text, since the backend returns events unchanged. Quotes are filled only from loaded messages, where every later change is loaded too.
