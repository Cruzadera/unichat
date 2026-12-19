# UniChat

UniChat is an early-stage desktop messaging project for Linux. Its goal is to bring WhatsApp and Telegram conversations into one interface, starting with Fedora KDE Plasma.

## Status

The initial audit and backlog are ready for review. The architecture is proposed, not approved. There is no runnable application yet.

## Proposed approach

- Build the desktop interface in Rust and keep UI, messaging logic, and local storage separate.
- Connect to a separate messaging backend through a Matrix-compatible client adapter. Keep backend-specific extensions outside the core and do not read bridge databases directly.
- Verify the first conversation-list prototype with synthetic data before connecting a real account.

[ZapFast](https://github.com/crmne/zapfast) is a UI reference. [TuiMessenger](https://github.com/whyyor/tuimessenger) is the backend being evaluated. UniChat is a separate project.

## Roadmap

1. Decide the license, backend operating mode, and proof-of-concept scope.
2. Validate local login and conversation synchronization against a synthetic backend.
3. Build the unified conversation list and the basic messaging flow.
4. Evaluate profiles, notifications, media, and KDE integration.

The [GitHub issue tracker](https://github.com/Cruzadera/unichat/issues) holds the audit backlog. A backlog item is not approval to implement an architecture or change an existing backend installation.

## Privacy and licensing

Use synthetic examples in public issues and tests. Do not include real chat names, room IDs, conversation content, or credentials.

## License

UniChat is licensed under the [MIT License](LICENSE). The choice, comparison with alternatives, and reuse boundaries are recorded in the [license decision](docs/license-decision.md).
