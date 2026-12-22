# Evaluation: streaming updates instead of long polling

- Issue: #44. Status: evaluated, not submitted upstream.
- Recommendation: do not propose it.

## Today

`/sync` with a `since` token waits up to 30 seconds and answers as soon as the store or the typing state changes. An answer carries at most 2000 new events and the client asks again at once. The backend runs on the same machine as the client.

## Comparison

| | Long poll (today) | SSE or WebSocket |
| --- | --- | --- |
| Delay | Answers on change; one local request to resume | Slightly lower |
| Idle cost | One request every 30 seconds | A held connection with keep-alives |
| Compatibility | Any Matrix client | Only clients written for it |
| Work | None | Server endpoint, client reconnect and resume logic |

## Why not

Over loopback the difference is not something a person would notice, and UniChat already has reconnection with backoff for the long poll. There is no measurement that shows a problem. Revisit if one appears.
