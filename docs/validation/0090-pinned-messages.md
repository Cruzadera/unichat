# Pinned messages (#90)

- Date: 2026-12-22
- Evidence: tests with synthetic data and the source of the bridges. **Observed by the owner with real pins:** Telegram showed the existing ones; WhatsApp showed one pinned after the change.

Pins need the backend of the owner's TuiMessenger fork, which keeps the room state `m.room.pinned_events` when a chat is opened, at most once a minute.

| | WhatsApp | Telegram |
|---|---|---|
| Source | the stored "Pinned a message" and "Unpinned a message" notices | the network, asked for the current pins |
| Pins made before this change | only those whose notice reached the backend | the newest 100 |
| Expiry | dropped after 30 days, though WhatsApp may unpin sooner | follows the network |

## Limits

- A Telegram pin changed while the chat is open appears on opening it again; a WhatsApp one at once.
- A live WhatsApp pin of a message the backend does not store is missed.
- A Telegram pin older than the stored history is named, but the window cannot go to it.
- The window looks at most 20 older pages for a pinned message.
