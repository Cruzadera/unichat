# UniChat

UniChat is an early-stage desktop messaging project for Linux. Its goal is to bring WhatsApp and Telegram conversations into one interface, starting with Fedora KDE Plasma.

## Status

UniChat is not ready for daily use: reading and writing have been tried with a real account, but nothing is released.

- **Working against a fake server:** login, a session kept in KWallet or GNOME Keyring, a live list of WhatsApp and Telegram conversations with network badges and search by name, each conversation's messages, with older ones loaded on scrolling up, writing and sending text with an emoji picker, and marking conversations as read or unread as ZapFast does, with a setting for read receipts, and typing indicators both ways, with their own setting, profile pictures, profiles imported from TuiMessenger, replies, edits, reactions, and deleted messages as they arrive, replying and reacting from the window, pictures in the conversation with a thumbnail cache, documents and videos opened through the desktop portal, sending files, profiles that filter the list, local pinned chats, and desktop notifications.
- **Missing:** editing and deleting from UniChat, and playing video or audio in the window.
- **Tried against a real TuiMessenger backend:** login, the conversation list, history, pictures and reconnection ([record](docs/validation/0073-real-backend.md)).
- **Also tried:** sending text, replies, reactions and files to a WhatsApp chat.
- **Not tried yet:** sending to Telegram.

## The backend

UniChat shows what a TuiMessenger backend on this computer serves; it does not start or manage one. By default TuiMessenger runs it inside its terminal interface, so closing that stops it. To keep it running in the background, starting with your login, use TuiMessenger's own service:

```sh
tuimessenger service install    # a systemd user unit
tuimessenger service status
tuimessenger service uninstall  # back to running inside the terminal interface
```

Opening TuiMessenger then attaches to the running service instead of starting a second backend.

## Desktop entry

`packaging/unichat.desktop` names the window (`unichat`) for the launcher and the task bar. A tray item counts the chats waiting to be read; muted ones and those the active profile hides are not counted. Closing the window still quits.

Starting at login is off until turned on in Settings, which also chooses the profile shown then.

Only one copy runs: launching again asks the running window to show itself. Wayland may only highlight it in the task bar.

A profile shows every chat of its networks plus the chats listed in it. Settings can import the profiles of TuiMessenger's `tuimessenger.yaml`: the file is only read, profiles with a name already taken are left alone, and networks UniChat does not have are reported.

## Running from a checkout

Plasma takes the window and task bar icon from an installed desktop entry. After `cargo build --release -p unichat-app`, `scripts/install-desktop.sh` adds one for your user that runs this build; `--remove` takes it away. The RPM installs its own, which this entry hides until it is removed.

## Releases

The [changelog](CHANGELOG.md) records what changes; [releasing](docs/releasing.md) describes the steps. Nothing has been released yet.

## RPM package

`scripts/build-rpm.sh` builds a package for Fedora from the committed files into `target/rpm`, without installing or publishing it. It needs `rpmbuild`, the Rust toolchain and the network or a filled Cargo cache.

## Development

Requires Rust 1.98 or later with `clippy` and `rustfmt` (on Fedora, `sudo dnf install cargo clippy rustfmt`).

To see the window with invented conversations and nothing else:

```sh
cargo run -p unichat-app -- --synthetic
```

To try the login, start the fake server and, in another terminal, UniChat. Enter the address, user, and password that the server prints. The session is saved in your keyring until you log out.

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

[ZapFast](https://github.com/crmne/zapfast) is a UI reference. [TuiMessenger](https://github.com/whyyor/tuimessenger) is the backend being evaluated. UniChat is a separate project.

## Roadmap

- [x] Decide the license and the proof-of-concept scope.
- [x] Build the unified conversation list on synthetic data.
- [x] Validate login and synchronization against a fake server.
- [x] Connect the window to the Matrix adapter, with a login screen.
- [ ] Connect to a real TuiMessenger backend, once its operating mode is settled.
- [x] Show message history in the window.
- [x] Send messages from the window.
- [ ] Add profiles, notifications, media, and KDE integration.

The [GitHub issue tracker](https://github.com/Cruzadera/unichat/issues) holds the audit backlog. A backlog item is not approval to change an existing backend installation.

Technical decisions are in [`docs/decisions`](docs/decisions), and the evidence behind them in [`docs/validation`](docs/validation).

## Privacy

Use synthetic examples in public issues and tests. Do not include real chat names, room IDs, conversation content, or credentials.

## License

UniChat is licensed under the [MIT License](LICENSE). The choice, comparison with alternatives, and reuse boundaries are recorded in the [license decision](docs/license-decision.md).
