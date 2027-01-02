# Decision: how videos are played

- Status: Accepted
- Date: 2027-01-02
- Issue: #128

## Context

Videos from WhatsApp and Telegram are mostly H.264 with AAC in MP4. They are played inside UniChat, with seeking, volume and full screen, from bytes that strangers send. The result has to build for the RPM and the AppImage.

## Decisions

| Decision | Choice | Reason |
| --- | --- | --- |
| Decoding | The system's `ffmpeg` and `ffprobe`, run as programs | Nothing new to compile or link, and a flaw in a decoder closes that program, not UniChat |
| What they may read | Only files, only MP4/MOV, Matroska/WebM and AVI, at most 8K | Some formats, such as playlists, name other files or addresses, whatever the file is called |
| Pictures | PPM images on a pipe, at 30 a second, no side over 1280 | Each says its size, which rotation changes; a few are held at a time |
| Sound | PCM on a pipe, to `pacat` or `pw-play` through `unichat-audio` | The same output as voice notes |
| Pause and seek | The programs end, and start again at the position | Simpler than talking to a running one |
| Storage | The file kept with its message, as for opening it before | Seeking needs a file; no save location is asked |

Rejected: GStreamer linked into UniChat gives clock and seeking done, but adds `-devel` packages to the RPM and CI, decodes inside UniChat and leaves the AppImage depending on the host's plugins. libmpv needs `unsafe` to draw and brings GPL terms to weigh. Rust-only decoders cover too few codecs.

## Consequences

- Without `ffmpeg` a video says so and can still be downloaded. The RPM recommends it; the AppImage uses the host's.
- The codecs are the system's. Fedora's `ffmpeg-free` reads H.264 through OpenH264, VP8, VP9, AV1 and MPEG-4, and no HEVC: such a video is reported.
- The position is counted from the clock. A machine that cannot decode in time would let the pictures fall behind the sound.
- Each resume or seek takes the time ffmpeg needs to start.
- A cut or damaged file stops where its data ends, with no message: ffmpeg ends without an error, and being stricter would refuse videos that play.
- A length the header does not say is measured by going through the file without decoding it.
- Silence in the middle of a sound track is skipped, so what follows it is heard early.
- A few bytes can claim an 8K picture, for which ffmpeg takes about 1 GB while it reads it.
- A video with no picture after 20 seconds is reported.
- `ffmpeg` runs as the user, without a sandbox.
- The tests need `ffmpeg`.
