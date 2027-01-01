# Decision: how voice notes and audio are played

- Status: Accepted
- Date: 2027-01-01
- Issue: #127

## Context

Voice notes from WhatsApp and Telegram are Opus in Ogg; other audio is usually MP3, M4A or Ogg. They are played inside the message, at 1x, 1.5x or 2x, from bytes that strangers send. The result has to build for the RPM and the AppImage.

## Decisions

| Decision | Choice | Reason |
| --- | --- | --- |
| Decoding | `symphonia` (MPL-2.0), plus `opus-decoder` (MIT or Apache-2.0) for Opus | Rust only, so nothing is linked and no build dependency is added. `opus-decoder` has no `unsafe` |
| Output | PCM piped to `pacat`, or `pw-play` where it is missing | No audio library to build against; the notification sounds already use a player program |
| Faster playback | Overlap and add in `unichat-audio` | Keeps the pitch without another dependency |
| Storage | The decoded audio of one message, in memory | Nothing is written to disk and no save location is asked |

Rejected: `cpal` needs the ALSA headers to build; GStreamer is a large runtime dependency the AppImage would take from the host; `libopus` bindings add a C build.

## Consequences

- One audio plays at a time, and leaving its conversation stops it.
- Without `pacat` and `pw-play` nothing is heard, and the message says so. The RPM recommends both; the AppImage uses the host's.
- The position shown is counted from the clock, so it can run ahead of the speakers by the latency of the audio server.
- AMR and other formats neither decoder reads are reported, and can still be downloaded.
- At most an hour of mono audio at 48 kHz is decoded, about 350 MB.
- `opus-decoder` is young. Compared with `libopus` on synthetic VoIP, narrowband, hybrid, 60 ms and stereo samples, its output was 55 dB or more above the difference.
