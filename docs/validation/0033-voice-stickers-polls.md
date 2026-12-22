# Voice notes, stickers, and polls

Status: **not measured**. No real bridge was contacted: access to the existing backend needs separate authorization (#14).

What follows comes from reading the TuiMessenger source (it depends on mautrix-whatsapp and mautrix-telegram v0.2611.0), used for protocol facts only. It says what TuiMessenger expects, not what the bridges were seen to send.

| Capability | Expected events | UniChat today | Changes it would need |
| --- | --- | --- | --- |
| Voice notes | `m.room.message` with `msgtype: m.audio`, marked with `org.matrix.msc3245.voice`, waveform and duration in `org.matrix.msc1767.audio` | Shown as an audio card, opened in the desktop's player | Adapter: read the mark, waveform and duration. Window: a voice row and in-window playback |
| Stickers | A separate `m.sticker` event: image content without `msgtype` | **Not shown at all**: only `m.room.message` is read | Adapter: take `m.sticker` as a picture. Animated formats would need their own decoding |
| Polls | Unknown: the TuiMessenger source has no poll handling | Not shown | Measure first. If the bridges use MSC3381 poll events, both adapter and window |

No backend change is known to be needed for voice notes or stickers.

## To measure

With authorization to use a real account: receive one of each from WhatsApp and Telegram and record the event type and content keys (never the content), then whether sending them back reaches the other side.
