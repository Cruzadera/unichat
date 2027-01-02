# Project license decision

- Status: Accepted
- Date: 2026-12-19
- Issue: #1 (M0 / 01)
- License: MIT

## Context

UniChat is an early-stage Linux desktop messaging client written in Rust. The repository does not yet contain application code or assets. The planned approach separates the Rust desktop UI, messaging logic, and local storage, and connects to a separate backend through a Matrix-compatible adapter.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference only, and [TuiMessenger](https://github.com/whyyor/tuimessenger) is a backend being evaluated. No third-party code or assets are copied into UniChat as part of this decision.

## Options considered

| License | Advantages | Trade-offs |
| --- | --- | --- |
| MIT | Short and permissive; broad compatibility with the Rust ecosystem; simple notice requirement; easy reuse in open and closed projects. | No express patent grant and no copyleft protection for downstream derivatives or network use. |
| Apache-2.0 | Permissive with an express patent grant, patent retaliation terms, and clear attribution and NOTICE requirements; common in the Rust ecosystem. | More formal compliance work for NOTICE files and changed-file notices; still no copyleft. |
| AGPL-3.0 | Strong copyleft that also covers network interaction; keeps distributed and network-served modifications open; includes patent terms. | Broader obligations for distributors and integrators, which can complicate reuse and mixing with other components. |

## Decision

UniChat is licensed under the MIT License, matching the existing `LICENSE` file and README declaration.

Reasons for the choice:

- There is no application code or asset requiring copyleft or patent terms at this stage.
- MIT keeps contribution and distribution obligations minimal while remaining compatible with the Rust crates the project is likely to use.
- The project is a local desktop client with no network service whose source availability needs to be enforced.
- ZapFast is used only as a UI reference and TuiMessenger is evaluated only as a separate backend, so neither requires a different project license today.
- Apache-2.0 would add patent and NOTICE formalities without a current need, and AGPL-3.0 would impose copyleft on downstream reuse without a current requirement.

Revisit this decision if direct reuse of incompatible third-party code or assets becomes necessary, or if the project starts distributing a network service whose users need source-availability guarantees.

## Reuse boundaries

- **TuiMessenger:** Do not copy any TuiMessenger code as part of this decision. Keep the evaluated backend separate behind the Matrix-compatible client adapter, and do not read bridge databases directly. Any future direct reuse of TuiMessenger code or assets requires a documented license review and compatible terms before inclusion.
- **ZapFast:** Use it as a UI reference only. Do not copy source code, icons, images, or other visual assets without verifying their license and adding any required attribution.
- **Third-party dependencies and assets:** Confirm that the license and attribution obligations are compatible with MIT distribution before adding them, and preserve copyright and permission notices. Review copyleft dependencies, such as GPL or AGPL components, before linking or bundling them.
- **Public issues and tests:** Use synthetic examples only. Do not include real chat names, room IDs, conversation content, or credentials.

## MPL-2.0 decoders

Added on 2027-01-01 (#127), for [decision 0127](decisions/0127-audio-playback.md). The `symphonia` crates, which decode audio, are MPL-2.0. This is our reading of the license text, not legal advice.

The MPL-2.0 is a copyleft of each file: UniChat stays MIT, and the license text goes in `THIRD-PARTY-NOTICES.txt` with the other crates'. Distributing the program requires telling recipients where the source of those files is (section 3.2): they are used unmodified, from crates.io, at the versions in `Cargo.lock`. A change to one of them would have to be published under the MPL-2.0.

`libopus`, BSD-3-Clause, is compiled into UniChat from the sources in the `opusic-sys` crate; its notice goes in the same file.

## Playing videos with ffmpeg

Added on 2027-01-02 (#128), for [decision 0128](decisions/0128-video-playback.md). UniChat runs the `ffmpeg` and `ffprobe` that the system has, as separate programs, and talks to them through their arguments and pipes. It does not link FFmpeg, include it or distribute it: the RPM only recommends it, and the AppImage takes the host's. So FFmpeg's terms, and the patent terms of the codecs it carries, stay with whoever installs it. This is our reading, not legal advice.

## Bundling the AGPL-3.0 backend

Added on 2026-12-28 (#104), for [decision 0104](decisions/0104-own-backend.md). It replaces the TuiMessenger boundary above where they differ: from 0.2.0 the package includes the backend, built from its own repository. This is our reading of the license text, not legal advice.

UniChat stays MIT. The backend is a separate program, in its own process, that UniChat talks to over the Matrix-compatible HTTP API. We treat the package as an aggregate (section 5, last paragraph), which does not extend the AGPL to the other parts. No backend code is copied into UniChat. The GNU FAQ on mere aggregation has not been reviewed yet.

The backend as a whole stays AGPL-3.0, as TuiMessenger and the `mautrix-telegram` and `mautrix-whatsapp` bridges are. Publishing a package that contains it requires:

- The AGPL-3.0 license text in the package, with existing copyright and third-party notices kept (sections 4 and 6).
- Prominent notices in the backend repository saying that it was modified, with a date, and that it is released under the AGPL-3.0 (section 5a and 5b).
- The Corresponding Source of the exact binary, offered at no charge next to where the package is downloaded, with clear directions (section 6d): the tagged commit, the Go modules built into it and the build scripts. It must stay available as long as the binary is offered.
- An offer of that source to anyone who interacts with a modified backend over a network (section 13). The backend is meant to listen on this computer only; keep the source link visible anyway.
- A `License:` field in `packaging/unichat.spec` that names both licenses, with the exact AGPL identifier checked against the bundled sources.

## Network icons

Added on 2027-01-01 (#148). The badge on a conversation's picture shows the WhatsApp or Telegram icon, only to say which network the conversation is on. This is our reading of the terms, not legal advice.

- Source: the `whatsapp` and `telegram` paths of [Simple Icons](https://simpleicons.org) 15.22.0, under CC0-1.0, which asks for no notice. `assets/networks/*.svg` sets each on a disc in the colour of its brand, and each PNG is its SVG at 72 px: `magick -background none rsvg:NAME.svg -strip PNG32:NAME.png`.
- CC0 covers the drawing, not the trademarks, which stay with their owners. The README says UniChat is not affiliated with them.
- Telegram: section 2.4 of the [API terms](https://core.telegram.org/api/terms) forbids using the official logo for the app, and UniChat has its own. The [press page](https://telegram.org/press) allows the logo in things such as "forward to Telegram" buttons, as long as nobody takes the app for an official one.
- WhatsApp: Meta's [brand page](https://www.meta.com/brand/resources/whatsapp/whatsapp-brand/) asks to use only the logos of its own brand resources, without changing them. Ours are not those files. To follow that rule, download them, accepting Meta's terms, and replace `assets/networks/whatsapp.png`.

## References

- [LICENSE](../LICENSE)
- [README](../README.md)
