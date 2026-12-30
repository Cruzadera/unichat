# Improve the UI/UX of the app (#125)

Objective: implement the 13 approved changes and a style guide. Branch: `feature/125-improve-the-ui-ux-of-the-app`.
Delivery: ask-on-risk, forecast ~1600 authored lines. Test runner: `cargo test --workspace --locked` (egui_kittest), fmt and clippy.

## Specs

Approved proposal: https://claude.ai/artifact/UQhLqVdccgN9HEtu5LPDfK. Its mockups are the visual target; local copies for this session
are `/tmp/claude-1000/s/927730259174/scratchpad/proposal/check/*.png` (renders) and `.../proposal/build.py` (exact sizes and colours).
Constraints: the Catppuccin Mocha colours and the yellow accent stay; no new dependencies, icons are drawn by the app; synthetic data only;
everything that works today keeps working (right-click menus, pins and the pinned bar, replies, reactions, mentions, pasting images,
downloads, drag and drop, accessible names). Not included: light theme, forwarding, playing audio or video, maps, backend or stored-data changes.
All UI text is English.

- S1 "Conversation header with avatar, name, network and whether it is a group; typing replaces that line." Avatar with network badge
  (same painting as the list), name, second line `Telegram · Group`, `WhatsApp · Group`, `Telegram` or `WhatsApp`; unknown network shows
  only `Group` for a group and nothing otherwise. A header bar on the sidebar colour with a bottom line.
- S2 "Compact bubbles: time on the last line, sender name inside the bubble with one colour per person, tighter grouping, width capped on
  wide windows, date pills." Time (and `edited`) sits at the end of the last text line when it fits, else below. The name appears inside the
  first bubble of a run, with a stable colour per sender from the palette; not when it equals the conversation name (existing rule).
  Consecutive messages of one sender sit 2 px apart, a change of sender or side about 10 px. Bubble width: at most 70 % of the timeline
  and at most 520 px. Radius 14. Dates are centred pills.
- S3 "One composer bar with attach, emoji and send icons." Rounded bar holding, in order, attach, emoji, the frameless message field and a
  round accent send button. The hint `Write a message` never wraps. Accessible names stay `Attach files`, `Emoji`, `Message`, `Send`;
  Enter sends and Shift+Enter breaks lines as today.
- S4 "Log out moves to Settings and asks for confirmation." The sidebar footer with user name and `Log out` goes away. Settings gets an
  `Account` group with the user name and `Log out…`, which opens a dialog with `Cancel` and `Log out`; only `Log out` ends the session.
  Without a session (synthetic data) no log out is offered. The account notice, when there is one, stays visible as a warning in the sidebar.
- S5 "Unread chats stand out (bold name, accent time); muted and pinned icons." For unread or marked-unread rows that are not muted and not
  selected: heavier name, accent time, preview in the text colour. Muted and pinned rows show a drawn icon (the pin replaces the 📌 emoji).
  Rows are about 62 px with radius 12.
- S6 "Lighter header: settings icon; connection state shown only when something is wrong." `Settings` becomes a gear button with that
  accessible name. Nothing is said while connected; otherwise a warning banner: `Connecting…`, `Can't reach the backend. Retrying…` or
  `Signed out`.
- S7 "Rounded search with a clear button, Ctrl+K to reach it and Esc to leave it." Magnifier, visible hint `Search` (accessible name
  `Search by name`), `Ctrl K` hint while empty, `Clear search` button while not empty. Ctrl+K focuses it from anywhere, including the message
  field (egui's text fields use Ctrl+K to delete, so it must be consumed first). Esc in it clears it and drops the focus, and nothing else.
- S8 "Outlined profile chips, and profile editing also from Settings." Chips are outlined pills with their count; the selected one has the
  accent border. Settings gets a `Profiles` group listing each with an `Edit <name>` button, plus `New profile`. Right-click stays.
- S9 "Settings in a centred column of cards with switches and a close button (Esc)." Header `Settings` with a `Close settings` button; column
  at most 600 px; one card per group (Privacy, Notifications, startup, Profiles, Account, and the TuiMessenger import when offered);
  switches replace checkboxes (same role and labels). `Play` buttons keep the accessible names `Play message sound` / `Play mention sound`.
  Esc closes Settings unless a dialog, menu or combo box is open.
- S10 "Profile editor with room to breathe, chat search and a clear main button." About 420 px wide with generous padding, network toggle
  chips, `And these chats` with the number chosen, a `Search chats` field filtering the list without losing hidden choices, rows with
  avatar, name and checkbox, and `Save` as the accent button. `Delete profile` / `Confirm delete` stay.
- S11 "Empty and error states with icon, title and a command you can copy." Icon, title and hint for: no conversation selected, no
  messages, history failed, empty list states. Backend unreachable with no conversations, in the main pane: `The backend is not running`,
  `UniChat reconnects by itself as soon as it answers. To start it:`, the command `systemctl --user start tuimessenger` in a box with a
  `Copy command` button, and `or open TuiMessenger`. No literal backticks. With conversations loaded, the list and chat stay, plus the banner.
- S12 "Log in: app icon, card, first empty field focused, show password." `assets/unichat.png` on a card of about 380 px; the first empty
  field is focused when the form appears (once, not every frame); `Show password` / `Hide password` button; errors with an alert icon.
  The password still leaves the form with its undo history, and is hidden again after submitting.
- S13 "Narrow windows (under 640 px) show one pane at a time, with a back button." With no conversation and not in Settings: the list alone,
  full width. Otherwise the conversation or Settings alone, with `Back to conversations`, which closes it (drafts are kept). Widening the
  window brings both panes back.
- S14 User, verbatim: "quiero que cuando se implemente este cambio de UI se haga un STYLE_GUIDE.md para que todas las nuevas
  funcionalidades a futuro sigan la misma linea de diseño". `STYLE_GUIDE.md` at the repository root, in English, describing what the code
  really does (colour tokens, type, spacing, radii, icons, components, states, keyboard, accessibility, narrow layout, UI text, a checklist
  for new features), linked from README.
- S15 User, verbatim: "cuando se termine esta issue necesito que actualices el README y agregar capturas de como se ve la app". After
  S1-S14, README describes the app as it then is and shows screenshots of it (conversation, settings, log in, narrow window at least),
  rendered from the final code with synthetic data only, kept under `docs/screenshots/`.

## Tasks

- T1 (P1) S1-S4, also the shared groundwork (drawn icons, tokens) · delegated · done, 10 tests RED then GREEN, suite, fmt and clippy clean · e074bda
- T2 (P2) S5-S8 · delegated · done, 8 tests RED then GREEN, suite, fmt and clippy clean · 60d7ec1
- T3 (P3) S9-S13 · delegated · done, 12 tests RED then GREEN, 340 pass, fmt and clippy clean; help texts kept, Account scrolls at 720 px · 795d49f
- T4 S14 style guide and README link · delegated · done · 992745f
- T5 S15 README and screenshots · inline · done, rendered headlessly from the final code with synthetic data · 992745f

Route: delegated by the context backstop (parent context past ~150k tokens); one writer at a time because the units share `app.rs` and `theme.rs`.

## Log

- L1 (2026-12-30) Issue #125, launched with `/issue-dev 125`: "Develop this issue with Organic Driven Development (ODD). The owner authorized
  local implementation of this issue by launching it." Issue: "Improve the look and ease of use of UniChat. The work starts with a design
  proposal that must be approved before any code is written." Acceptance: "The implemented screens match the approved proposal. Existing
  features keep working. Screenshots and the proposal use synthetic data only."
- L2 (2026-12-30) User: "si, apruebo los 13 cambios ademas quiero que cuando se implemente este cambio de UI se haga un STYLE_GUIDE.md para que
  todas las nuevas funcionalidades a futuro sigan la misma linea de diseño". Approval recorded in the issue (comment 8223880925), authorized.
- L3 Baseline at 6d43dde: tests pass (secret-store test ignored by design), `fmt --check` and `clippy -D warnings` clean.
  fmt/clippy are not installed; extracted to `/tmp/claude-1000/s/927730259174/scratchpad/lint.ceaKVW/usr/bin` (prepend to PATH).
- L4 Leave the untracked `.atl/` out of every commit.
- L5 (2026-12-30) User: "Otra cosa, cuando se termine esta issue necesito que actualices el README y agregar capturas de como se ve la app".
  Added as S15/T5.
- L6 Final candidate: `fmt --check`, `clippy -D warnings`, `cargo test --workspace --locked` (340 passed) and `scripts/test-secret-store.sh`
  pass. Not tried: the real window on a desktop session and a real account; screens were checked through headless renders.
