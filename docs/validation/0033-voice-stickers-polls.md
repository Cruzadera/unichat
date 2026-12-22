# Voice notes, stickers and polls (#33)

- Date: 2026-12-22
- Evidence: the source of the installed backend (TuiMessenger `0.1.8-profiles`, mautrix bridges `v0.2611.0`), read and not run. **Nothing here is measured on real messages.**

| Capability | WhatsApp | Telegram |
|---|---|---|
| Voice note | `m.audio` marked as voice, with its duration | the same |
| Sticker | `m.sticker` | `m.sticker`; video stickers arrive as video |
| Poll | `org.matrix.msc3381.poll.start` with a text body | plain text message |
| Voting | `poll.response` events | needs backend changes |

## What UniChat does

Before this record, stickers and WhatsApp polls did not appear at all. Now:

- a still sticker is drawn without a bubble; a moving one (Lottie) is a card that opens it;
- a voice note is a card with its duration that opens in the desktop's player;
- a poll is its question and options, without votes.

## Not supported

Playing audio in the window, moving stickers, voting, creating polls, and sending voice notes or stickers.

## Backend changes needed

Telegram polls: the bridge sends them as text (`extev_polls` is off), and no route fetches their results. Nothing else is evident from the source.
