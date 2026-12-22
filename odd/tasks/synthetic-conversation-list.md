# Synthetic conversation list

Objective: a desktop window listing synthetic WhatsApp and Telegram conversations together, built only on the `MessagingBackend` port.
Branch: `feat/synthetic-conversation-list`. Delivery: `ask-on-risk`, local commits only, no push. Runner: `cargo test --workspace --locked`.

## Specs

- **S1** (#5): Cargo workspace with core, Matrix adapter, store, and app crates. "A clean checkout can run the documented checks and CI runs the same checks."
- **S2** (#9): "Model conversations, messages, contacts, attachments, reactions, notifications, and networks independently of I/O and UI types." "The core model builds independently and its tests use synthetic values."
- **S3** (#10): "The architecture can exercise the port with a fake backend without network or storage dependencies."
- **S4** (#7): "Record whether a window renders under Wayland and identify any compatibility constraints for the app crate." fastframe v0.20.0 and egui 0.38, no messaging backend started.
- **S5** (#15): "Synthetic WhatsApp and Telegram rows render together with the expected badges."
- **S6** (#17): "A synthetic list can be filtered by conversation name without a backend search request."

Out of scope: real accounts, Matrix login and sync, sending from the UI, message timeline. #14 also needs the Matrix adapter boundary, so this feature does not complete it.

## Tasks

- [x] T1 (S1): workspace, toolchain floor, CI, documented checks. Route: inline.
- [x] T2 (S2, S3): domain model, port, and event-driven conversation list. Route: inline.
- [x] T3 (S4, S5, S6): app window, synthetic backend, badges, search, Wayland record. Route: inline.

## Log

- **L1** (2026-12-22), original request verbatim: "Necesito que me ayudes al desarrollo de mi app unichat es decir una interfaz grafica parecida a zapfast pero con la posibilidad de tener telegram y whatsapp en un unico cliente. (tuiMessenger). Todo esto lo he hecho planeando las issues en mi repo de github, pero voy a aprovechar que tengo mas tokens para hacerlo directamente aqui en claude code en vez de opencode. https://github.com/Cruzadera/unichat"
- **L2** (2026-12-22), approval of the four-crate architecture and this first delivery, verbatim: "si apruebo la aquitectura"
- **L3** (2026-12-22), destination for anything published, verbatim: "todo lo que subas tiene que ser a mi github que es el personal, y con gh que esta instalado en mi SO"
- **L4**: T2 RED 8 of 11 list tests failing on a stub, then GREEN. T3 RED 5 of 7 window tests failing on a stub, then GREEN. The window was also checked on real Wayland; see `docs/validation/0007-fastframe-egui-wayland.md`.
- **L5**: Rust 1.98 was not available locally (1.100.1 was used), so the minimum toolchain and the CI workflow are unproven until CI runs.
