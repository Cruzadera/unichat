# Pinned messages (#90)

UniChat branch `feat/pinned-messages`; backend branch of the same name in the TuiMessenger fork (local only, never pushed). Delivery: PR with automerge for UniChat. Tests: `cargo test --workspace --locked`; `go test -tags <Makefile TAGS> ./...` in the fork.

## Specs

- S1: "falta por recuperar los mensajes fijados en un chat grupal, ya sea de whatsapp o telegram" — "bueno chat grupal o con una sola persona".
- S2 (contract): the backend keeps room state `m.room.pinned_events` (state key empty): `{"pinned": [event IDs, oldest first], "com.tuimessenger.pinned": [{"event_id", "sender_name", "body", "origin_server_ts"}]}`, one detail per ID. Written only when it changes; an empty list after the last unpin. It reaches clients in initial and incremental sync.
- S3: refreshed, in the background and throttled per room, when a plain Matrix client opens a chat.
- S4 (Telegram): the current pins, including old ones, asked from the network.
- S5 (WhatsApp): rebuilt from the stored "Pinned a message" / "Unpinned a message" notices; a pin older than 30 days is dropped. Assumption: the notices keep no duration.
- S6: any failure keeps the previous state.
- S7 (window): the pinned messages are shown above the conversation as ZapFast does; clicking one goes to the message. Pinning from UniChat is out of scope.
- S8: install over the daily backend only after keeping a copy of the current binary.

## Tasks

- T1 backend, S2-S6 (delegated) — done: fork 7ca3483, fdb5c79, 47b4c9a; independent verifier passed
- T2 window, S2, S7 (inline) — done: 4dd0bc1, dd15b5f (verifier found the bar showing only its title; fixed and rechecked)
- T3 install and check, S8 (inline) — installed, old binary kept; the owner sees real pins on both networks (fork 649609b)

## Log

- L1 (2026-12-22): "Escribe otra issue y es que falta por recuperar los mensajes fijados en un chat grupal, ya sea de whatsapp o telegram"; then authorization to change the TuiMessenger fork: "si, te autorizo".
- L2 (2026-12-22): "vale, en Telegram si lo veo es Whatsapp donde no los veia". Cause: the refresh ran only on opening a chat, before the pin notice arrived; fixed to refresh on the notice. Then "si ya aparece".
