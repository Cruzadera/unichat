# Preview links in messages (#144)

Branch `feature/144-0-3-0-preview-links-in-messages`, one pull request. Runner: `cargo test --workspace --locked`. Delivery: `ask-on-risk`.

## Specs

- S1. "Show a card under the message with the page title, description and image, when available."
- S2. "Clicking the card opens the link in the browser, as clicking the link does today."
- S3. "A message with a link to a page with preview data shows the card."
- S4. "A message whose link has no preview data looks as it does today."
- S5. The preview data is only what the network attaches to the message: "Solo la de la red (Recomendado)". UniChat fetches no page and no image from outside the backend.
- S6. README and changelog describe the card and its limit (assumption: as in earlier issues).

### Bridge facts (unichat-backend a0b659a, mautrix 0.34, bridges 0.2612; source read)

- Both bridges put `com.beeper.linkpreviews` in the message: `matched_url`, `og:title`, `og:description`, `og:image` (`mxc://`). An empty list means none.
- Telegram may send it later, as an `m.replace` with `com.beeper.dont_render_edited: true`.
- Links sent from UniChat get no preview data: the backend fetches none.

## Tasks

- [x] T1. Core and Matrix adapter: read the preview from messages and edits; a hidden edit does not mark the message as edited (S1, S4, S5). Inline. `9bb6364`.
- [x] T2. Window: the card, its image and opening the link; synthetic example (S1-S4). Inline. `9bb6364`.
- [x] T3. README and changelog (S6). Inline. `9bb6364`.

## Log

- L1. "/issue-dev 144 Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." (2027-01-01). Specs quote issue #144.
- L2. (2027-01-01) Asked where the preview data comes from; the owner answered "Solo la de la red (Recomendado)" (S5).
- L3. Choices (assumptions): the card opens the link of the text that matches the preview, else the preview's bare domain when the text writes it outside every link, else the only link, else the preview's own web address; only `http(s)`; the card names the host and shows the full address on hover. One card per message.
- L4. Evidence (2027-01-01), uncommitted: RED seen for the adapter (3), timeline (2) and window (3) tests; then `cargo test --workspace --locked` 466 passed, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo fmt --all --check` clean on Rust 1.98. The card was rendered from the synthetic backend and looked at. Not tried against a real backend or account. RDD is off (global). Risk: item 2 (a remote sender chooses what the card opens); independent verification next.
- L5. (2027-01-01) Independent verification found a long host cut short, some addresses with a card naming no host, and a bare-domain preview opening another link. All three reproduced, fixed (host read with the `url` crate, never truncated, no card without one) and covered by tests; the recheck passed every `S#`. Then `cargo test --workspace --locked` 472 passed, clippy and fmt clean on Rust 1.98.
- L6. Open, not blocking: a bare-domain preview also matches inside a longer word or an email address; the card names the host without its port (hovering shows it); a crafted message with thousands of links is slow to draw. Not tried against a real backend or account.
- L7. (2027-01-01) Delivery authorized as push, PR and merge (#151). `main` had gained shared locations (#126); merged into the branch keeping both cards. On the merge, 489 tests passed, clippy and fmt clean on Rust 1.98.
