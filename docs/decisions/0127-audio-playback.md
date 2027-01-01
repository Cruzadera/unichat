# Decision: how voice notes and audio are played

- Status: Accepted
- Date: 2027-01-01
- Issue: #127

## Context

Voice notes from WhatsApp and Telegram are Opus in Ogg; other audio is usually MP3, M4A or Ogg. They are played inside the message, at 1x, 1.5x or 2x, from bytes that strangers send. The result has to build for the RPM and the AppImage.

## Decisions

| Decision | Choice | Reason |
| --- | --- | --- |
| Decoding | `symphonia` (MPL-2.0), with `libopus` (BSD-3-Clause) for Opus through `symphonia-adapter-libopus` | `libopus` is the reference decoder, used and fuzzed widely. It is built into the program, so nothing new is needed to run |
| Containers | Ogg, MP4, MP3, AAC, FLAC and WAV. No Matroska or WebM, and ID3v2 tags are skipped unread | Their tags nest without limit: a small file overflowed the stack and closed the program |
| Output | PCM piped to `pacat`, or `pw-play` where it is missing | No audio library to build against; the notification sounds already use a player program |
| Faster playback | Overlap and add in `unichat-audio` | Keeps the pitch without another dependency |
| Storage | The decoded audio of one message, in memory | Nothing is written to disk and no save location is asked |

Rejected: `cpal` needs the ALSA headers to build; GStreamer is a large runtime dependency the AppImage would take from the host. For Opus, `opus-decoder` took 12 s to read a minute of audio, against 0.1 s for `libopus`; `ropus` is as fast, but is a recent port that indexes without bounds checks.

## Consequences

- One audio plays at a time, and leaving its conversation stops it.
- Without `pacat` and `pw-play` nothing is heard, and the message says so. The RPM recommends both; the AppImage uses the host's.
- The position shown is counted from the clock, so it can run ahead of the speakers by the latency of the audio server.
- Building needs CMake and a C compiler.
- AMR, WebM and other formats that are not read are reported, and can still be downloaded.
- Files that claim a sample rate outside 4 to 192 kHz are refused, as are Vorbis headers asking for larger codebooks than any encoder writes: a few kilobytes could ask for gigabytes.
- Decoding runs inside UniChat, so a flaw in a decoder not found yet could still close it. Decoding in a process of its own would contain that, and is not done.
- At most an hour of mono audio at 48 kHz is decoded, about 350 MB.
