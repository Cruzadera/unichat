# Message timeline and bubbles

Objective: opening a conversation shows its messages, with older ones loaded on scrolling up.
Branch: `feat/message-timeline`. Delivery: one pull request with automerge to Cruzadera/unichat, after independent checks. Runner: `cargo test --workspace --locked`.

## Specs

- **S1** (#19): "Page older messages through the Matrix messages endpoint and bound the working set to the visible window." "Synthetic history verifies correct order, pagination, and a bounded in-memory window."
- **S2** (#20): "Build the message bubble UI with safe inline markup." "Synthetic examples cover supported markup and preserve readable plain text." No code is reused from ZapFast.

Out of scope: composer (#21), replies, edits, and reactions (#22), read markers (#23), media previews (#31).

### Design

**Core**
- `Message` gains `sender_name: String` and `spans: Vec<Span>`. `body` stays the readable plain text. `spans` is empty for unformatted messages; otherwise it is the formatted text. `Span { text, style: SpanStyle { bold, italic, strikethrough, code }, link: Option<String> }`.
- Port: `load_messages(&self, conversation: &ConversationId, before: Option<&PageToken>) -> Result<(), BackendError>`, non-blocking. `None` asks for the newest page. The outcome is `DomainEvent::HistoryLoaded { conversation_id, before: Option<PageToken>, messages, older: Option<PageToken> }`, messages oldest first and `older` absent at the beginning of the history, or `DomainEvent::HistoryFailed { conversation_id, before, error }`. `PageToken` is an opaque string ID.
- `DomainEvent::MessagesMissed(ConversationId)`: messages were skipped, so a shown timeline has a gap.
- `Timeline`: the messages of one open conversation. Pure state, no I/O. It says which page to request next, takes the events, and ignores events of other conversations or for pages it did not ask for.
  - Keeps pages, so that evicting one leaves the token that loads it again. At most `MAX_MESSAGES` (400) stay in memory. Loading older pages beyond that evicts the newest page; the timeline is then no longer at the latest message, ignores live messages, and offers a reload of the newest page. Live messages beyond the limit evict the oldest pages; if that is impossible, the newest page is requested again.
  - No duplicates by message ID. A live message that arrives while the newest page loads is kept.
  - `MessagesMissed` requests the newest page again and replaces the content when it arrives.
  - A failed page can be retried and is never retried in a loop by itself.

**Matrix adapter**
- `GET /_matrix/client/v3/rooms/{room}/messages` with `dir=b`, `limit=50`, `filter={"lazy_load_members":true}`, and `from` only when there is a token. Timeout 60 s, because TuiMessenger may fetch from the network for up to 30 s. The chunk arrives newest first. `end` absent, or equal to `from`, means the beginning. Fewer messages than asked for does not. A page without readable messages but with an `end` continues by itself, a bounded number of times, then returns the empty page with its token.
- Sender names come from the `m.room.member` events in the answer's `state`; for live messages from the room's members; otherwise the user ID's localpart.
- Requests of different conversations run concurrently, and never delay sync or sending. Stopping cancels them.
- A `limited` timeline in any sync but the first emits `MessagesMissed`, before that room's `MessageReceived` events.
- `formatted_body` with `format` `org.matrix.custom.html` becomes spans in the adapter; HTML never leaves it. Supported: `b strong i em del s strike code pre a br p div h1-h6 blockquote ul ol li`, and entities. `mx-reply` and its content are dropped. Other tags disappear and their text stays. Links only with `http`, `https`, or `mailto`; others become plain text. The parser is a small, iterative one with no new dependency, never panics on malformed input, and stays linear.

**App**
- Bubbles: outgoing right, incoming left, at most about 70% of the width, with the time. A day separator between days. The sender's name above the first of consecutive incoming messages, unless it equals the conversation's name.
- Attachments show as a line such as `Photo: photo.jpg`; captions appear below.
- Text is selectable. Links open in the browser on click and show their real address on hover. Plain `http(s)` addresses in unformatted text are links too.
- Opens at the newest message and follows new ones while at the bottom. Older pages load when the view gets near the top, and the visible message must not move when they arrive.
- States: loading, no messages, failed with "Try again", and "Show latest messages" when the newest page was evicted.
- Only the open conversation's timeline is kept. The synthetic backend gets invented history with several pages, both directions, markup, links, a long message, and attachments. The fake homeserver serves `/messages` in pages, and its sample data uses it.

## Tasks

- [x] T1 (S1): core types, `Timeline`, adapter paging and gaps. Route: delegated (context backstop).
- [x] T2 (S2): markup, bubbles, and the timeline view. Route: delegated together with T1.

## Log

- **L1** (2026-12-22), requests verbatim: "si esta todo bien, continua entonces", after the proposal "Arranco con el historial (#19) y las burbujas de mensajes (#20), para que al hacer clic en un chat se lea la conversación."
- **L2**: Checked in mautrix-whatsapp and mautrix-telegram v0.2611.0: both send formatting as `formatted_body` HTML. TuiMessenger pages only backwards (`dir=b`).
- **L3**: T1 and T2 written by one delegated writer, RED before GREEN per area (`fb967b0`). Both a group and a direct conversation were looked at in the real window on Wayland with synthetic data.
- **L4**: The independent verifier found four blockers: a live message shown before a hidden gap, eviction of the messages on screen, quadratic time on hostile punctuation, and misplaced links after right-to-left text. Fixed, with regression tests, together with automatic retries of a failed page, circular tokens, and copied link addresses.
- **L5**: Known limits: after a failed reload of the newest page, older pages load only once "Try again" succeeds. All kept messages are laid out in every frame; the verifier measured 11 ms for 400 long ones with links in an optimized build. egui's own text selection is still imprecise in right-to-left text.
- **L6**: Risk: items 2 (content written by others), 3 (the port), 4 (concurrent loads), and 5 (seven transitive dependencies through eframe's `links` and `clipboard`).
- **L7**: The verifier confirmed the fixes and found two minor regressions. Repeated requests in a busy conversation are fixed with a test. Accepted: a message that a network delivers late, with an old time, exactly while the newest page loads, may stay hidden until the conversation is opened again.
- **L8**: The first CI run failed in the right-to-left link test. Without a Hebrew font, epaint puts glyphs of no width where the link starts, and the test counted them. Reproduced by hiding the system fonts; only the test was wrong. The suite passes with and without them.
