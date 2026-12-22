# Proposal draft: a summarized chat list

- Issue: #43. Status: draft, not submitted upstream.
- Recommendation: measure first; propose only if the first sync is slow with a real account.

## Today

A sync without a usable `since` token returns, for every joined room, its whole current state (every member event included) and up to the requested number of timeline events (UniChat asks for 20). The filter's other options, such as lazy-loaded members, are ignored. UniChat keeps no store of its own, so this happens at every start.

## Expected benefit

The list needs one line per room: name, network, last message and unread state. Large groups would no longer send every member at start. The size of the gain is unknown: nothing has been measured against a real account (#73).

## Draft contract

`GET /_matrix/client/unstable/com.tuimessenger/rooms`, authenticated, returns:

```json
{
  "next_batch": "s1_0",
  "rooms": [{
    "room_id": "!room:synthetic.test",
    "name": "Synthetic group",
    "network": "whatsapp",
    "avatar_url": "mxc://synthetic.test/a",
    "last_event": {},
    "unread_count": 2,
    "marked_unread": false,
    "muted": false
  }]
}
```

`next_batch` is a normal sync token, so the client continues with `/sync`. Members and other state are then fetched when a room is opened.

A smaller alternative with no new endpoint: honour `lazy_load_members` in `/sync`, as `/messages` requests already ask. It helps any Matrix client and is the better first proposal.
