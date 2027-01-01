# Decision: maps of shared locations

- Status: Accepted
- Date: 2027-01-01
- Issue: #126

## Context

A shared location is shown as a card with a map preview. Fetching map images tells their provider which places are in the owner's chats. What the bridges of the pinned backend (mautrix-whatsapp and mautrix-telegram v0.2612.0) send, read from their source:

| | WhatsApp | Telegram |
| --- | --- | --- |
| Position | `geo_uri` | `geo_uri` |
| Name and address | In the text, when the sender gives them | Venues only |
| Map picture | `info.thumbnail_url`, when the sender's app sends one | Never |
| Live location | The first position only | The first position only |

Neither bridge passes on later positions of a live location. mautrix-telegram does convert edits, but it tells them apart by a hash of the text and the media ID, and a location has neither, so it drops them. UniChat still applies an edit of a location, which another client or a later bridge may send.

## Decision

UniChat shows the map picture that comes with the message and nothing else. No map is ever fetched from elsewhere. Without a picture the card draws plain streets that stand for no place, with the pin.

A click opens the position in [OpenStreetMap](https://www.openstreetmap.org/) in the web browser. Nothing about the place leaves the computer before that click.

## Consequences

- Telegram locations, and WhatsApp ones without a picture, have no real map preview, unlike in the official clients.
- A setting to fetch maps was rejected for now: it needs caching, attribution, following the provider's usage policy, and it shares places with a third party.
