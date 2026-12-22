# Source network of a Matrix room

- Issue: #8 (M0 / 08)
- Date: 2026-12-22

## Mapping

mautrix bridges describe themselves in each room with an `m.bridge` state event, and with the same content under the older name `uk.half-shot.bridge`. UniChat reads `content.protocol.id` from both:

| `protocol.id` | Domain network |
| --- | --- |
| `whatsapp` | `WhatsApp` |
| `telegram` | `Telegram` |
| anything else | `Unknown` |

The identifiers come from the `mautrix-whatsapp` and `mautrix-telegram` connectors, v0.2611.0. The event type and protocol identifier stay inside `unichat-matrix`; the domain only sees `Network`.

## Unknown network

A room is `Unknown`, and shown without a badge, when it has no bridge event, when its protocol is not in the table, or when its bridge events disagree. Room names and member IDs are never used to guess. An emptied bridge event stops counting.

## Evidence

Synthetic fixtures in `crates/unichat-matrix/src/room.rs` cover every case above, and `tests/contract` receives rooms of both networks through a fake homeserver. No real room was inspected, so the mapping has yet to be seen on a real TuiMessenger backend.
