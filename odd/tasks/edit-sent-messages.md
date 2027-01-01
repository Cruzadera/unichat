# Edit sent messages (#121)

Branch `feature/121-0-3-0-edit-sent-messages`, one pull request. Runner: `cargo test --workspace --locked`. Delivery: `ask-on-risk`.

## Specs

- S1. "Your own text messages offer an edit action." "Editing is not offered on other people's messages."
- S2. "Editing loads the text into the composer, shows which message is being edited and can be cancelled with Escape, restoring the previous draft."
- S3. "Pressing Enter sends the edit; the message updates in place and is marked as edited." "The edit reaches the other network and replaces the original message there."
- S4. "Up arrow in an empty composer edits your last message."
- S5. "Where a network limits editing (for example, WhatsApp's time window), the action is not offered or the failure is shown; the original stays."
- S6. "A failed edit is reported and the typed text is not lost."
- S7. "An edit with no changes, or emptied, sends nothing."
- S8. "Synthetic cases cover the content sent, cancelling and failures."
- S9. "Amplia el scope y actualiza el README": the README (and the changelog) describe editing and its limits.

### Bridge facts (unichat-backend a0b659a, mautrix 0.34, bridges 0.2612)

- An edit is an `m.room.message` with `m.new_content` and `m.relates_to: m.replace`.
- The backend stores it and answers with success before the bridge sees it. A refusal arrives later as a `com.beeper.message_send_status` event (`status: FAIL_*`, `m.reference` to the edit), so the client must take the edit back itself.
- WhatsApp's bridge refuses edits after 15 minutes. Telegram's refuses them after 48 hours in most chats, but not all (Saved Messages, some channels), which UniChat cannot tell apart.

### Choices (assumptions, not in the issue)

- The action is hidden after 15 minutes on WhatsApp only; elsewhere it is offered and a refusal is shown.
- Messages with attachments are not editable (captions are out of scope), nor is anything that is not a plain text (polls, locations, contacts, notices).
- Up arrow edits the last message that can be edited, skipping files.
- Enter on an emptied text keeps the editing open; Enter on an unchanged one closes it.

## Tasks

- [x] T1. Core and Matrix adapter: send an edit, take back a refused one, report the failure (S3, S5, S6, S8). Inline. `4a32f13`.
- [x] T2. Window: action, composer editing, Up arrow, failures (S1-S8). Inline. `d773a7d`.
- [x] T3. README and changelog (S9). Inline. `d773a7d`.

## Log

- L1. "/issue-dev 121 Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." (2027-01-01). Specs quote issue #121.
- L2. "Amplia el scope y actualiza el README" (2027-01-01), read as: add the README to the scope. Assumption: nothing else was meant to grow.
- L3. Evidence (2027-01-01), uncommitted: RED seen for the core, adapter and window tests; then `cargo test --workspace --locked` green, `cargo clippy --workspace --all-targets --locked -- -D warnings` clean and `cargo fmt --all --check` clean on Rust 1.98. A focus theft found in own review was reproduced and fixed. RDD is off (global). Risk: item 3; independent verification next.
- L4. (2027-01-01) Independent verification found a mention moved inside another word, edit offered on non-texts, Enter on an unchanged `@name` opening the list, and a pending quote lost on an unrelated failure. All four reproduced, fixed and covered by tests; recheck requested. Known gap: a refusal that arrives while UniChat is closed is not reported (the original still comes back).
- L5. (2027-01-01) Recheck: mention position and the typed `@name` fixed; more texts the bridges write for other things still offered Edit (polls, games, business replies, invites, payments, channel posts). All covered by one rule in the adapter with a test per case. That last rule was checked by those tests, not by a further verifier round. Build output shared with the verifier had made one run reuse its binary, so every check was repeated from an empty target directory.
- L6. (2027-01-01) Each commit built alone; on the last, tests, clippy and fmt clean (Rust 1.98). Not tried against a real backend or account. Open: a refusal arriving while UniChat is closed is not reported; a quote of an already edited message may read as not loaded after an unrelated refusal; whether WhatsApp keeps the quote when a reply is edited. Delivery: about 1400 lines, above the 400 heuristic; one pull request as the issue asks, unless the owner wants it split.
