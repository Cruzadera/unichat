# Proposal draft: real thumbnails

- Issue: #45. Status: draft, not submitted upstream.
- Recommendation: worth proposing once measured with real pictures.

## Today

The `thumbnail` media routes return the original file. UniChat downloads it, scales it, and keeps the small copy on disk. Media is local or fetched by the bridge on first use.

## Baseline and benefit

The first view of each picture moves and decodes the full file. A thumbnail would avoid that decode in the client. It would not avoid the bridge's download from the network, and the backend would do the decoding instead, so the machine as a whole saves little unless the result is cached and reused. No real sizes or times have been measured (#73).

## Draft contract

The standard Matrix one, so no client needs special code: `GET /_matrix/client/v1/media/thumbnail/{server}/{mediaId}?width=W&height=H&method=scale` returns an image no larger than needed, generated once and cached. For a type it cannot scale, or a picture already small enough, it returns the original, as today.
