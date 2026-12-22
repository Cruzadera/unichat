# UniChat

UniChat is an early-stage desktop messaging project for Linux. Its goal is to bring WhatsApp and Telegram conversations into one interface, starting with Fedora KDE Plasma.

## Status

The architecture is approved. The application opens a window with invented WhatsApp and Telegram conversations in one list, which can be searched by name. It does not connect to any account yet.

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
| `unichat-matrix` | Matrix client adapter for the port. Not implemented yet. |
| `unichat-store` | The backend session, in the system's secret storage. Later, configuration, profiles, and cache. |
| `unichat-app` | Desktop interface. |

## Approach

- Build the desktop interface in Rust and keep UI, messaging logic, and local storage separate.
- Connect to a separate messaging backend through a Matrix-compatible client adapter. Keep backend-specific extensions outside the core and do not read bridge databases directly.
- Verify the first conversation-list prototype with synthetic data before connecting a real account.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference. [TuiMessenger](https://github.com/whyyor/tuimessenger) is the backend being evaluated. UniChat is a separate project.

## Roadmap

1. Decide the license, backend operating mode, and proof-of-concept scope.
2. Validate local login and conversation synchronization against a synthetic backend.
3. Build the unified conversation list and the basic messaging flow.
4. Evaluate profiles, notifications, media, and KDE integration.

The [GitHub issue tracker](https://github.com/Cruzadera/unichat/issues) holds the audit backlog. A backlog item is not approval to change an existing backend installation.

## Privacy and licensing

Use synthetic examples in public issues and tests. Do not include real chat names, room IDs, conversation content, or credentials.

## License

UniChat is licensed under the [MIT License](LICENSE). The choice, comparison with alternatives, and reuse boundaries are recorded in the [license decision](docs/license-decision.md).
