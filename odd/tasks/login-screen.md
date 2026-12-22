# Login screen and Matrix-backed window

Objective: the window logs in, keeps its session, and lists rooms from the Matrix adapter, proven against the fake homeserver.
Branch: `feat/login-screen`. Delivery: one pull request, published with `gh` to Cruzadera/unichat only when approved. Runner: `cargo test --workspace --locked`.

## Specs

- **S1** (#14): "Display a room list from the Matrix adapter, first with a synthetic backend. Any access to the existing backend requires separate authorization." "The proof of concept displays synthetic rooms using the app and adapter boundary without exposing real room data."
- **S2** (proposal accepted in L1): a login screen; the session is kept in the system secret storage and restored at the next start; signing out; a revoked session returns to the login screen.

Assumption: `--synthetic` keeps the invented conversations available without any backend.

## Tasks

- [x] T1 (S1): share the fake homeserver as a development crate that can also be run by hand. Route: inline.
- [x] T2 (S1, S2): accounts port, login screen, and connection of the window to the adapter. Route: inline.

## Log

- **L1** (2026-12-22), original request verbatim: "Ya esta mergeado, continua", accepting the proposal "Lo siguiente es la #14: pantalla de login y conectar la ventana al adaptador, todavía contra el servidor falso."
- **L2**: T2 RED 7 of 7 window tests failing on an empty shell, then GREEN. The built program was also run on Wayland against the fake homeserver and a disposable GNOME Keyring: the first run logged in, the second restored the session.
- **L3**: Risk: item 2 (credentials and session handling), so T2 gets an independent verifier.
- **L4**: The independent verifier found S1 met and one blocker in S2: Ctrl+Z brought a submitted password back, even after logging out. Fixed, together with a silent backend delaying the local logout, and a pointless logout for synthetic data. Each has a regression test that failed first.
- **L5**: Known limit: closing the window in the moment between the backend accepting a login and UniChat saving it leaves an unused session on the backend.
- **L6** (2026-12-22), later request verbatim: "si, configuralo y activa el automerge en tus PRs a main. Una cosa deberia de hacer protected la rama main no?" Done in the repository settings.
