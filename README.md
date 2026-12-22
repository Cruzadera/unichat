# UniChat

UniChat is an early-stage desktop messaging project for Linux. Its goal is to bring WhatsApp and Telegram conversations into one interface, starting with Fedora KDE Plasma.

## Status

UniChat cannot be used with real accounts yet.

- **Working:** a window that lists invented WhatsApp and Telegram conversations together, with network badges, unread counts, and search by name.
- **Built, but not connected to the window:** login, synchronization, and text sending over the Matrix client API, tested only against a fake server, and session storage in KWallet or GNOME Keyring.
- **Missing:** a login screen, message history, and the message composer.

## Development

Requires Rust 1.98 or later with `clippy` and `rustfmt` (on Fedora, `sudo dnf install cargo clippy rustfmt`).

```sh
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
| `unichat-store` | The backend session, in the system's secret storage. Later, configuration, profiles, and cache. |
| `unichat-app` | Desktop interface. |

## Approach

- Build the desktop interface in Rust and keep UI, messaging logic, and local storage separate.
- Connect to a separate messaging backend through a Matrix-compatible client adapter. Keep backend-specific extensions outside the core and do not read bridge databases directly.
- Verify every step with synthetic data before connecting a real account.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference. [TuiMessenger](https://github.com/whyyor/tuimessenger) is the backend being evaluated. UniChat is a separate project.

## Roadmap

- [x] Decide the license and the proof-of-concept scope.
- [x] Build the unified conversation list on synthetic data.
- [x] Validate login and synchronization against a fake server.
- [ ] Connect the window to the Matrix adapter, with a login screen.
- [ ] Connect to a real TuiMessenger backend, once its operating mode is settled.
- [ ] Show message history and send messages from the window.
- [ ] Add profiles, notifications, media, and KDE integration.

The [GitHub issue tracker](https://github.com/Cruzadera/unichat/issues) holds the audit backlog. A backlog item is not approval to change an existing backend installation.

Technical decisions are in [`docs/decisions`](docs/decisions), and the evidence behind them in [`docs/validation`](docs/validation).

## Privacy

Use synthetic examples in public issues and tests. Do not include real chat names, room IDs, conversation content, or credentials.

## License

UniChat is licensed under the [MIT License](LICENSE). The choice, comparison with alternatives, and reuse boundaries are recorded in the [license decision](docs/license-decision.md).
