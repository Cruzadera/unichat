# UniChat

UniChat is an early-stage desktop messaging project for Linux. Its goal is to bring WhatsApp and Telegram conversations into one interface, starting with Fedora KDE Plasma.

## Screenshots

All of them show invented conversations.

![The conversation list beside a group conversation](docs/screenshots/conversation.png)

| Settings | Log in |
| --- | --- |
| ![Settings as cards, with switches](docs/screenshots/settings.png) | ![The log in card](docs/screenshots/login.png) |

<img src="docs/screenshots/narrow.png" alt="A conversation alone in a narrow window, with a button back to the list" width="360">

## Install

On Fedora 44 or 45 (x86_64), download the `.rpm` file of the [latest release](https://github.com/Cruzadera/unichat/releases/latest) and run this in the folder where it was saved:

```sh
sudo dnf install ./unichat-*.x86_64.rpm
```

Then open **UniChat** from the application launcher. The first time, it sets up its [backend](#the-backend) and offers to connect your chats: choose a network and scan the QR code with your phone.

- **Coming from TuiMessenger?** Choose **Not now** and [move your accounts](#moving-from-tuimessenger) instead of connecting them again.
- **Upgrading from 0.1.0?** UniChat keeps using TuiMessenger until you [move your accounts](#moving-from-tuimessenger).

On other distributions there is an AppImage, which includes no backend: it needs a separate one running on the same computer.

## Status

UniChat is not ready for daily use: reading and writing have been tried with a real account by one person, on Fedora KDE Plasma.

- **Working against a fake server:** login, a session kept in KWallet or GNOME Keyring, a live list of WhatsApp and Telegram conversations with the icon of their network and search by name (Ctrl+K reaches it, Esc clears it and leaves), each conversation's messages, with older ones loaded on scrolling up, writing and sending text with an emoji picker, and marking conversations as read or unread as ZapFast does, with a setting for read receipts, and typing indicators both ways, with their own setting, profile pictures, profiles imported from TuiMessenger, replies, edits, reactions, and deleted messages as they arrive, replying and reacting from the window, [editing sent messages](#editing-messages), [link previews](#link-previews), pictures in the conversation with a thumbnail cache, documents opened through the desktop portal, sending files, [shared locations](#shared-locations) as cards, profiles that filter the list, local pinned chats, desktop notifications, mentioning group members with `@`, connecting WhatsApp and Telegram by QR code or phone number, seeing and disconnecting those accounts, [playing voice notes and audio](#voice-notes-and-audio), [playing videos](#videos), and a [light and a dark theme](#themes).
- **Missing:** deleting from UniChat.
- **Tried with invented data:** installing and upgrading the Fedora package, starting its backend, and moving a TuiMessenger installation.
- **Tried against a real TuiMessenger backend:** login, the conversation list, history, pictures and reconnection ([record](docs/validation/0073-real-backend.md)).
- **Also tried:** sending text, replies, reactions and files to a WhatsApp chat.
- **Not tried yet:** sending to Telegram, editing a sent message, playing a received voice note or video, and connecting an account from UniChat.

## Voice notes and audio

Voice notes and audio files play in their message: play and pause, a progress line that can be clicked, dragged or moved with the arrow keys, and 1x, 1.5x or 2x at the same pitch. The download button saves the file as before.

Limits:

- Not tried yet with a voice note from a real account.
- One plays at a time, and leaving the conversation or opening Settings stops it.
- It needs `pacat` or `pw-play`, which the Fedora package recommends.
- Opus, Vorbis, MP3, AAC, FLAC and WAV are read; other formats, such as AMR, can only be downloaded.

## Videos

A click on a video plays it over the window: play and pause, a position that can be clicked or dragged, volume and full screen, with **Download** beside them. Space plays or pauses, the left and right arrows move 5 seconds, up and down change the volume, F fills the screen and Escape goes back.

Limits:

- Not tried yet with a video from a real account.
- It needs `ffmpeg` and `ffprobe`, which the Fedora package recommends, and `pacat` or `pw-play` for the sound.
- The codecs are your system's. Fedora's `ffmpeg-free` plays H.264, VP8, VP9 and AV1 but not HEVC; a video that cannot be played is reported and can still be downloaded.
- Pictures are shown at 30 a second, scaled to at most 1280 pixels a side.

## Notifications

A new message is announced unless its chat is open and focused, muted or hidden by the profile. UniChat plays the sounds itself with `pw-play` or `paplay`, because KDE Plasma says nothing for a notification that replaces another; without either there is no sound. The bundled sounds are UniChat's own.

Limits:

- Mentions and replies are only as good as what the backend sends: `m.mentions`, or a reply to one of your messages received in this run. A network that sends neither sounds like any other message.
- Clicking a notification opens the chat, but Wayland does not let an open window take the focus: the desktop only marks it in the taskbar.
- Only the latest 32 chats notified can still be clicked or cleared, and quitting leaves the notifications on the desktop.
- The first notification of a chat may come without its picture, while it is downloaded.

## Themes

Under **Settings → Appearance**, **Theme** is **System**, **Light** or **Dark**, and changes at once. **System**, the default, follows the desktop's preference as the XDG settings portal tells it; a desktop that says it has none gets the light theme, and one without the portal the dark one. A picture seen large is on black in either theme.

- Not tried yet in a real window on a light desktop: the screens were checked as rendered by the tests.

## Editing messages

Your own text messages have **Edit** in their menu and a ✏️ button beside them, and the Up arrow in an empty field edits the last one. Enter sends the change and Escape leaves the message as it was, bringing back what you were writing. The message is then marked as edited on both ends.

Limits:

- Not tried yet against a real backend or account.
- Only texts: the caption of a file cannot be changed.
- WhatsApp takes edits for 15 minutes, so UniChat stops offering them then. Telegram stops at 48 hours in most chats but not all, so UniChat always offers it there.
- When the network refuses an edit, the original text comes back, and yours is kept to send again or discard.
- An edit is sent as plain text with its mentions: bold, italics and links behind other words are lost.
- The pinned message bar may still show the text of a refused edit.

## Link previews

A message with a link shows a card with the page's title, description and picture when WhatsApp or Telegram attached them to it; clicking the card opens the link, and hovering it shows the address.

- UniChat visits no website to make a card, so a page you never open does not learn your IP address.
- So a link sent from UniChat has no card. Links you receive, or send from your phone, do when the network made a preview.
- The preview is what the network or the sender's app says about the page. Check the address before trusting it.

## Mentions

Typing `@` in a group lists its members; the one chosen is sent as a Matrix mention, which the bridges turn into their own.

Limits:

- Not tried yet against a real backend or account.
- Phone search works on WhatsApp only, and not for people whose number WhatsApp hides. Telegram's bridge does not give phone numbers.
- The members are those the backend knows: the Telegram bridge may list only part of a large group, and cannot mention a person it has not seen.

## Shared locations

A shared location is a card with a pin, and with the place's name and address when the message has them. A click opens it in OpenStreetMap, in your web browser.

The map on the card is the picture that came with the message. UniChat never fetches maps, because that would tell their provider where the place is ([decision](docs/decisions/0126-shared-locations.md)).

Limits:

- Telegram sends no map picture, so its locations show plain drawn streets, not a real map.
- A live location shows only the position it started at: neither WhatsApp's nor Telegram's bridge passes on where it goes next.
- Not tried yet against a real backend or account.

## The backend

With the Fedora package, opening UniChat is enough. The package includes [unichat-backend](https://github.com/Cruzadera/unichat-backend), which serves WhatsApp and Telegram and runs next to TuiMessenger without sharing data, port or service. The first time, UniChat makes up a password for it, keeps it in your keyring, starts its systemd user service and logs in. Each time it opens after that, it starts the service if needed and restarts one older than the installed program. It warns when the backend does not start or is not compatible.

The first time, with no account connected and no conversations, UniChat offers to connect one; later, **Settings → Connected accounts → Connect…** does. Choose Telegram or WhatsApp and scan the QR code with your phone (in Telegram, **Settings → Devices**; in WhatsApp, **Linked devices**), or use your phone number and a code instead. UniChat turns the network on, asks for the Telegram two-step verification password if the account has one, and shows a new code when one expires. Connecting has been tried against a fake server only, not with a real account.

**Settings → Connected accounts** shows how each network is and disconnects its account, after asking: UniChat logs out on the network too, and the conversations already received stay.

The released package carries UniChat's Telegram app keys, so Telegram needs nothing more. A package you build yourself has none unless `TELEGRAM_API_ID` and `TELEGRAM_API_HASH` are set while building. To use your own, create them at [my.telegram.org](https://my.telegram.org) and save them in **Settings → Connected accounts → Advanced options**. Yours are used instead of any the backend was built with. The backend reads them when it starts, so UniChat restarts its own; restart any other backend yourself. To go back, delete them from the `telegram` section of the backend's `config.yaml`, as UniChat cannot show or remove them.

- The service is started, not enabled: it keeps running after UniChat closes, until your desktop session ends. `systemctl --user enable unichat-backend` also starts it with the session.
- The password is UniChat's: one chosen with `-set-password` is replaced the next time UniChat has to log in.
- After logging out from Settings, or when a session of another backend ends, UniChat stays on the login screen until you choose **Connect to UniChat's backend** or log in to another one.
- The AppImage and a build from a checkout include no backend: log in with the address, user and password of yours.

### Moving from TuiMessenger

With the package and a TuiMessenger on the same computer, **Settings → TuiMessenger → Move accounts…** takes its WhatsApp and Telegram accounts to UniChat's backend, only after you confirm. Close TuiMessenger's window first; its service may be running. Accounts of other networks, such as Slack or Instagram, do not move.

UniChat stops TuiMessenger's service, copies its data folder and compares every byte, turns the service off, renames the old folder to `tuimessenger.before-unichat-<time>` and only then starts its backend on the copy. If any step fails, TuiMessenger is left as it was, and a copy that UniChat's backend was already given is kept in `unichat-backend.failed-<time>`. What UniChat's backend had before a move is kept in `unichat-backend.replaced-<time>`. All these folders are in `~/.local/share` unless TuiMessenger's service names another one. While the backup is there, the move is not offered again. Past chats of other networks may still be listed, without new messages.

Those folders hold your chat sessions. Never run two backends on the same session, not even on a copy: WhatsApp or Telegram can end it.

To go back to TuiMessenger, or to recover from a move cut short (a power failure, for instance), look first for `~/.local/share/tuimessenger.before-unichat-<time>`.

**If there is no such folder**, your data never left `tuimessenger`: do not move it. Delete `unichat-backend.incoming` if it is there, and run `systemctl --user enable --now tuimessenger`.

**If there is one**, quit UniChat and take its copy out of use before bringing the backup back. Skip the `mv` of a folder that is not there:

```sh
systemctl --user disable --now unichat-backend
systemctl --user stop tuimessenger
mv ~/.local/share/unichat-backend ~/.local/share/unichat-backend.unused
# TuiMessenger makes an empty one when it is opened after the move.
mv ~/.local/share/tuimessenger ~/.local/share/tuimessenger.empty
mv ~/.local/share/tuimessenger.before-unichat-<time> ~/.local/share/tuimessenger
systemctl --user enable --now tuimessenger
```

Delete `unichat-backend.incoming` if it is there. Messages sent since the move may not decrypt in the old data, and a network may ask you to link it again.

With TuiMessenger as the backend instead: by default TuiMessenger runs it inside its terminal interface, so closing that stops it. To keep it running in the background, starting with your login, use TuiMessenger's own service:

```sh
tuimessenger service install    # a systemd user unit
tuimessenger service status
tuimessenger service uninstall  # back to running inside the terminal interface
```

Opening TuiMessenger then attaches to the running service instead of starting a second backend.

While UniChat is not connected, a warning above the list says whether it is connecting, cannot reach the backend and is retrying, or is signed out. If the backend is the one from the package, UniChat cannot reach it and there are no conversations to show, it also says how to start it, with a button that copies the command.

## Desktop entry

`packaging/unichat.desktop` names the window (`unichat`) for the launcher and the task bar. A tray item counts the chats waiting to be read; muted ones and those the active profile hides are not counted. Closing the window still quits.

Starting at login is off until turned on in Settings, which also chooses the profile shown then.

Only one copy runs: launching again asks the running window to show itself. Wayland may only highlight it in the task bar.

In a window narrower than 640 points, the list, a conversation or Settings is shown alone, with a button back to the conversations. Settings closes with its close button or Esc.

A profile shows every chat of its networks plus the chats listed in it, which can be searched while choosing them. Profiles are created and edited from the chips above the list (right-click a chip) or from Settings. Settings can import the profiles of TuiMessenger's `tuimessenger.yaml`: the file is only read, profiles with a name already taken are left alone, and networks UniChat does not have are reported.

## Running from a checkout

Plasma takes the window and task bar icon from an installed desktop entry. After `cargo build --release -p unichat-app`, `scripts/install-desktop.sh` adds one for your user that runs this build; `--remove` takes it away. The RPM installs its own, which this entry hides until it is removed.

## Releases

The [changelog](CHANGELOG.md) records what changes; [releasing](docs/releasing.md) describes the steps. The first release is 0.1.0.

## Packages

Each [release](https://github.com/Cruzadera/unichat/releases) holds an RPM for Fedora, an AppImage for other distributions (x86_64), the source of the backend in the RPM and their checksums. To build them from a checkout:

- `scripts/build-rpm.sh`, into `target/rpm`, from the committed files and the pinned backend, with the backend's source next to the package; needs `rpmbuild`, `git`, `make`, `cmake`, the `golang` and `systemd-rpm-macros` packages and the network.
- `scripts/build-appimage.sh`, into `target/appimage`; needs `curl` and `cmake`.

Neither installs or publishes anything.

Both need from the system: a Wayland or X11 session with OpenGL, a secret service (KWallet or GNOME Keyring) to keep the session and the backend's password, the desktop portals to open files, a status tray for the unread count, and a backend on the same computer, which only the RPM includes.

The AppImage adds its launcher entry and icon only when asked: `./UniChat-*.AppImage --install-desktop-entry` (and `--remove-desktop-entry`).

## Development

Requires Rust 1.98 or later with `clippy` and `rustfmt`, and CMake with a C compiler, which build `libopus` (on Fedora, `sudo dnf install cargo clippy rustfmt gcc cmake`).

Interface changes follow the [style guide](STYLE_GUIDE.md).

To see the window with invented conversations and nothing else:

```sh
cargo run -p unichat-app -- --synthetic
```

To try the login, start the fake server and, in another terminal, UniChat. Enter the address, user, and password that the server prints. The session is saved in your keyring until you log out from Settings. With the Fedora package installed and no session kept, UniChat connects to the package's backend by itself: log out to reach the form.

```sh
cargo run -p fake-homeserver
cargo run -p unichat-app
```

CI runs these checks:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
scripts/test-secret-store.sh
```

The last one needs `dbus-run-session` and `gnome-keyring-daemon`. It starts a throwaway keyring on a private D-Bus session and never contacts your own.

| Crate | Responsibility |
| --- | --- |
| `unichat-core` | Domain model and the `MessagingBackend` port. No I/O or UI types. |
| `unichat-matrix` | Matrix client adapter for the port. Accepts only a backend on this computer. |
| `unichat-store` | The backend session, in the system's secret storage, and the profile file. Later, configuration and cache. |
| `unichat-app` | Desktop interface. |
| `fake-homeserver` | A fake backend with invented data, for tests and for trying the login. |

## Approach

- Build the desktop interface in Rust and keep UI, messaging logic, and local storage separate.
- Connect to a separate messaging backend through a Matrix-compatible client adapter. Keep backend-specific extensions outside the core and do not read bridge databases directly.
- Verify every step with synthetic data before connecting a real account.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference. The backend is [unichat-backend](https://github.com/Cruzadera/unichat-backend), UniChat's fork of [TuiMessenger](https://github.com/whyyor/tuimessenger), under the AGPL-3.0, which adds what pinned messages need. UniChat is a separate project.

## Roadmap

- [x] Decide the license and the proof-of-concept scope.
- [x] Build the unified conversation list on synthetic data.
- [x] Validate login and synchronization against a fake server.
- [x] Connect the window to the Matrix adapter, with a login screen.
- [x] Connect to a real TuiMessenger backend.
- [x] Show message history in the window.
- [x] Send messages from the window.
- [x] Add profiles, notifications, media, and KDE integration.

The [GitHub issue tracker](https://github.com/Cruzadera/unichat/issues) holds the audit backlog. A backlog item is not approval to change an existing backend installation.

Technical decisions are in [`docs/decisions`](docs/decisions), and the evidence behind them in [`docs/validation`](docs/validation).

## Privacy

Use synthetic examples in public issues and tests. Do not include real chat names, room IDs, conversation content, or credentials.

## License

UniChat is licensed under the [MIT License](LICENSE). The choice, comparison with alternatives, and reuse boundaries are recorded in the [license decision](docs/license-decision.md).

WhatsApp and Telegram, and their logos, are trademarks of their respective owners. UniChat is not affiliated with, endorsed or sponsored by either; the icons only show which network a conversation is on.
