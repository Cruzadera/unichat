# Evaluation: searching message text

- Issue: #46. Status: evaluated, not submitted upstream.
- Recommendation: propose the standard Matrix search, as an opt-in feature of UniChat.

## Two different searches

The field in the sidebar filters conversations by name, locally, over what is already loaded. It stays as it is. Searching what messages say needs the backend: UniChat holds only the pages it has shown.

## Scope

The backend's database already has a full-text index of message text, but the client API exposes no search route. The standard one is `POST /_matrix/client/v3/search` (`room_events`), with a search term, an optional room filter and pagination. Results cover only history the backend has; older messages still on the network would not be found, and the interface should say so.

## Privacy

- Terms and results stay on this machine. They must not be logged or kept by UniChat.
- Deleted and edited messages must be reflected in results.
- The active profile must limit which conversations are searched.
- Any holder of the access token can already page through all history; search makes finding things in it much faster, which matters if the token leaks.
