# Decision: own backend, networks, Telegram keys, data and migration

- Status: Accepted
- Date: 2026-12-28
- Issue: #104 (parent: #103)
- Supersedes: [0002](0002-tuimessenger-operating-mode.md)
- Amended by #145: UniChat no longer moves a TuiMessenger installation or imports its profiles. It had no users to carry over.

## Context

Version 0.2.0 installs from a single package and connects Telegram and WhatsApp by scanning a QR code, without opening a terminal or TuiMessenger. These decisions come before the implementation, which belongs to the sibling issues of #103. Until it ships, UniChat keeps behaving as decision 0002 describes.

## Decisions

| Decision | Choice | Reason |
| --- | --- | --- |
| Where the backend lives | Its own public repository, separate from UniChat: [Cruzadera/unichat-backend](https://github.com/Cruzadera/unichat-backend) | Separates AGPL-3.0 from MIT and eases taking upstream changes |
| Networks | Only WhatsApp and Telegram | They are the ones UniChat shows |
| Telegram keys | UniChat's own, with the option to use yours, which take priority | Installing only requires scanning the QR |
| Folder and port | Specific to UniChat | Can coexist with TuiMessenger without sharing data |
| Existing installation | Migrated only on request, with a previous copy | The folder holds sessions and encryption keys |
| `com.tuimessenger.*` names in the provisioning API and pin data | Kept | Renaming breaks the TuiMessenger client and existing pins |

Two backends must never use the same session at once, not even from a copy of the folder.

## Consequences

- UniChat takes on managing its own backend, which decision 0002 ruled out.
- `unichat-backend` listens on `127.0.0.1:28008`, keeps its data in `~/.local/share/unichat-backend` and installs `unichat-backend.service`. Without a password set, it makes one up on start and leaves it in `client-password` (mode 0600) in that folder. UniChat replaces it with one of its own, kept in the keyring, the first time it logs in (#106, #109).
- UniChat can set that password without a terminal with `unichat-backend -password-stdin`. A build takes UniChat's Telegram keys from `TELEGRAM_API_ID` and `TELEGRAM_API_HASH`, never from the repository; keys in `config.yaml` take priority. `/_matrix/client/versions` reports the version (`com.tuimessenger.server`) and pinned-message support (`com.tuimessenger.pinned`) (#107).
- UniChat moves a TuiMessenger installation only when asked: its backend works on a compared copy, and the old folder is renamed, not edited. Turning the old service off is not enough, because `tuimessenger tui` starts an installed service even when disabled (#110).
- The obligations of bundling an AGPL-3.0 backend are in the [license decision](../license-decision.md#bundling-the-agpl-30-backend).

## Telegram API terms

Reviewed on 2026-12-28: [API Terms of Service](https://core.telegram.org/api/terms) and [Obtaining api_id](https://core.telegram.org/api/obtaining_api_id). The Security Guidelines and content licensing terms they link to were not reviewed. This is not legal advice.

### Shipping application keys

Each application must use its own `api_id` (terms 2.1), and the sample key is not suitable for released apps. Neither page says whether an `api_hash` may be published inside a public package or repository. Accepted risk: Telegram can limit or discontinue a key, which would affect everyone using the shipped one. The option to use your own keys is the fallback.

### To meet before publishing

| Term | Requirement | State in UniChat |
| --- | --- | --- |
| 2.2 | Say prominently, in store descriptions and in the app's introduction, that it uses the Telegram API | To check |
| 2.3, 2.4 | No "Telegram" in the app title unless preceded by "Unofficial"; no official logo | Title complies; logo to check |
| 1.4 | Do not tamper with read statuses, and do not prevent typing statuses from being sent | **Conflict**: UniChat has settings that turn both off |
| 1.4 | Do not stop self-destructing content from disappearing, or online statuses from being shown | To check |
| 1.5 | Do not use Telegram data to train or deploy AI or machine learning models | Complies |
| 3.3 | An app that shows channel content must support official sponsored messages | **Conflict**: the Telegram bridge brings broadcast channels and there is no sponsored message support |

If Telegram reports a breach and it is not fixed within 10 days, API access is discontinued (terms 4.2). The two conflicts are still open. On 2027-01-01 the owner accepted their risk, and that the keys can be extracted from the package, so releases from 0.2.0 ship UniChat's keys.
