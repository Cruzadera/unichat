# Forward messages to other conversations (#129)

Objective: forward one message to one or more WhatsApp or Telegram conversations.
Branch: `feature/129-0-3-0-forward-messages-to-other-conversa`. Delivery: single PR. Runner: `cargo test --workspace --locked`.

## Specs

- S1. "Each message offers "Forward"."
- S2. "A picker lists conversations, with search by name, and allows choosing one or more."
- S3. "Text and attachments are forwarded, including between WhatsApp and Telegram."
- S4. "The forwarded message reaches the chosen conversations on their network."
- S5. "Attachments arrive identical to the original, without asking for a save location."
- S6. "Cancelling sends nothing."
- S7. "A failure is reported for each conversation that did not receive the message."
- S8. "Synthetic cases cover text, attachments, several recipients, cancelling and failures."
- S9. "Matrix has no forward event, so this most likely means sending the content again. Check whether each bridge can mark it as forwarded; if not, it arrives as a new message."
- Out of scope: "Selecting several messages at once."

Checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`.

## Tasks

- T1 (S3, S4, S5, S7, S9; inline): core port, Matrix adapter, fake homeserver, contract tests. Status: done, `ecfb71f`; 7 contract tests red, then green.
- T2 (S1, S2, S6, S7, S8; inline): "Forward" action, picker, failure notice, app tests, README and CHANGELOG. Status: done, `5ab05b4`; 8 app tests red, then green. Verification fixes (L7) are in the commit after it.

Both inline: T2 builds on the port of T1, so they are not independent units.

## Log

- L1 (2027-01-02): "/issue-dev 129 Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it. [...] Commit with Conventional Commits in English, without AI attribution. Do not push, open pull requests, write issues or comments on GitHub without the owner's approval in this chat [...]"
- L2 (bridge sources, read not run): mautrix-whatsapp v0.2612.0 `ToWhatsApp` marks a message as forwarded when its content has `org.matrix.msc4553.forwarded` (`content` holds what is sent). mautrix-telegram v0.2612.0 ignores the field and sends the top-level content: it arrives as a new message.
- L3: the copy is built from the event the backend holds (`GET /rooms/{room}/event/{id}`) and keeps its `mxc://` address, so nothing is downloaded or uploaded again. An edited message takes the text shown, without formatting: the backend has no way to read the edit back.
- L4: the backend answers a send before the network takes it; a refusal arrives as `com.beeper.message_send_status` and is reported for forwards too.
- L5 (2027-01-02, T1+T2): `cargo test --workspace --locked` passes; `cargo fmt` and `cargo clippy -D warnings` pass in a `rust:1.98` container (not installed on the host). Dialog, notice and menu checked in a rendered screenshot of synthetic data, wide and narrow. One video test failed once under load and passed on rerun.
- L6: not verified against a real backend, bridge or account. Limits are in the README: Telegram protected chats are not detected.
- L7 (2027-01-02): independent verification found two leaks (S3, S5): the channel name and what the Telegram bridge quotes travelled with the copy. Both fixed in `forward.rs`, with 2 contract tests red then green; recheck passed. Also corrected in the README: WhatsApp view-once files, if one ever arrives, are not detectable; Telegram polls arrive as text and are forwardable. Risk: none of the high-risk list (new trait method and event are internal to the workspace).
