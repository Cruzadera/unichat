# UniChat style guide

Follow this when you change the interface: reuse the tokens and helpers below, so that a new feature looks and behaves like the rest of the app. Paths are relative to `crates/unichat-app/src`.

## Principles

- One dark theme: Catppuccin Mocha with a yellow accent.
- Colours, fonts and shared radii come from `theme.rs`. Icons come from `icons.rs`.
- Every control has an accessible name. Tests find controls by it.
- Warnings appear only when something is wrong. Nothing announces that all is well.
- What works with the pointer today (right-click menus, drag and drop) keeps working.

## Colour

Use these names, never raw hex values. The palette constants are private to `theme.rs`.

| Token | Hex | Use |
|---|---|---|
| `SIDEBAR` | `#181825` | Sidebar, header bars, dialogs, login card |
| `CONTENT` | `#1e1e2e` | Main pane |
| `FIELD` | `#313244` | Text fields, composer bar, settings cards |
| `HOVERED` | `#252536` | Row or chip under the pointer |
| `SELECTED` | `#313244` | Selected row |
| `TEXT` | `#cdd6f4` | Main text |
| `MUTED_TEXT` | `#a6adc8` | Hints, times, secondary lines |
| `ACCENT` | `#f9e2af` | Primary action, focus, links, unread |
| `WARNING` | `#fab387` | Errors, warnings, destructive actions |
| `MAP_PIN` | `#f38ba8` | The pin of a shared location, edged with `ON_ACCENT` |
| `ON_ACCENT` | `#11111b` | Text and icons on `ACCENT` and `WARNING` |
| `INCOMING` / `OUTGOING` | `#313244` / `#454142` | Bubbles |
| `QUOTE_INCOMING` / `QUOTE_OUTGOING` | `#1e1e2e` / `#313244` | Quote inside a bubble |
| `AVATAR` | `#45475a` | Initials circle, muted unread count |
| `LINE` | `#313244` | Line under a header, above dialog buttons |
| `OUTLINE` | `#45475a` | Unselected chip, card divider, command box |
| `KEY_EDGE` | `#585b70` | Keycap, empty checkbox, edge of a hovered button in a card |
| `CONTROL_HOVERED` | `#45475a` | Hovered icon button, buttons inside cards |
| `CHIP_SELECTED` | `#454142` | Selected chip |
| `PILL` | `#313244` | Date pill |
| `CODE_BOX` | `#11111b` | Command to copy |

- `theme::sender(name)` gives each person a stable colour.
- `theme::network_icon(network)` gives the network's icon for the badge on a conversation's picture, or `None`. The icons keep their brand's colours, not the palette's ([license decision](docs/license-decision.md)).
- `theme::install` also styles what egui draws by itself (menus, popups, plain buttons).

**Contrast.** Text needs a ratio of at least 4.5 on its background. The test `every_text_can_be_read_on_what_it_is_drawn_on` in `theme.rs` lists the pairs. When you draw text in a new combination, add the pair there.

## Typography

Pick a font with `theme::regular`, `medium`, `semibold`, `bold` or `monospace`, each taking a size. Plain labels and buttons keep egui's default style.

| Size | Weight | Use |
|---|---|---|
| 20 | bold / semibold | App name / login title |
| 18 | semibold | Page, dialog and empty-state titles |
| 16 | semibold | Conversation header name |
| 14.5 | regular (names: medium, bold if unread) | Messages, composer, list names |
| 14 | regular (buttons: semibold) | Fields, setting titles, chat rows |
| 13 | regular | Previews, chips, banners, login labels |
| 12–12.5 | regular (titles: semibold or bold) | Help text, second lines, quotes, date pills |
| 11 | regular | Message time, keycap |

Settings card titles are `bold(12.0)` in `ACCENT`.

## Spacing and radii

| Where | Value |
|---|---|
| Sidebar margin | 10 |
| Header bar side margin | 16, or 8 in a narrow window |
| Settings column | 600 wide at most (`SETTINGS_WIDTH`) |
| Settings card | rows at least 40 high, 14 padding, 10 after the card |
| Dialog | 22 margin, 10 between items |
| Login card | 380 wide, 28 margin |
| Messages | 2 between one sender's run, 10 on a change of sender or side |
| Bubble | at most 70 % of the timeline and 520 wide |

| Radius token | Value | Token | Value |
|---|---|---|---|
| `BAR_RADIUS` | 24 | `GROUP_RADIUS`, `ROW_RADIUS` | 12 |
| `SEARCH_RADIUS` | 18 | `CARD_RADIUS`, `CONTROL_RADIUS`, `PILL_RADIUS` | 10 |
| `DIALOG_RADIUS` | 16 | `BUTTON_RADIUS` | 8 |
| `BUBBLE_RADIUS`, `CHIP_RADIUS` | 14 | `QUOTE_RADIUS` | 6 |

Small details (checkbox, keycap, badge) use literal radii. Use a token for any new surface or control.

## Icons

Icons are stroke drawings on a 24 by 24 grid, with `y` growing downwards. There are no icon fonts or image files for them.

To add one:

1. Add a `pub(crate) const NAME: Icon` in `icons.rs`, built from `Part::Line`, `Closed`, `Circle`, `Dot` and `Arc`.
2. Draw it with `icons::button`, `icons::primary_button` or `icons::paint`.

Use a drawn icon, not an emoji or a text character. The pinned bar (`📌`) and the reply's cancel button (`×`) are older exceptions.

## Components

| Need | Call | Notes |
|---|---|---|
| Icon-only button | `icons::button(ui, icon, name, side)` | Sides in use: 34 headers, 36 composer, 30 rows, 28 (new profile, show password), 26 (clear search) |
| The one main action, as an icon | `icons::primary_button` | Round, accent (Send) |
| Main action with text | `Button` filled `ACCENT`, text `ON_ACCENT` | Save, Log in |
| Confirm a destructive action | `Button` filled `WARNING`, text `ON_ACCENT` | Log out |
| Start a destructive action | Plain button, text `WARNING` | Delete profile, Log out… |
| Settings group | `settings::card(ui, title, rows)` | Separate rows with `settings::divider` |
| Settings row | `settings::row` | `Titled::ByItself` for a label; `Titled::ByControl` when the control carries the name |
| On/off setting | `settings::switch` | Use it instead of a checkbox row |
| Buttons and lists in a card or dialog | `settings::control_visuals` | `card` already applies it |
| Page header | `header::bar`, `header::back_button` | |
| Search field | `search::field` | Magnifier, hint, clear button, optional shortcut |
| Other framed field | `search::bar` | Accent outline while focused |
| Avatar with network badge | `sidebar::face`, `sidebar::paint_avatar` | Call `face` only for what is on screen |
| Shared location | `location_card::LocationCard` | Draws streets when no map picture came; never fetch one |
| Centre content in a pane | `empty::centred` | |
| Emoji picker contents | `composer::emoji_list` | |
| Voice note or audio in a message | `audio::card` | Round accent play (32), progress line, speed chip, the bubble's download button |

The chips (`pill`) and the chat rows of the profile editor are private to `profiles.rs`. Move a helper out before you copy it.

In a long list, draw only the visible rows with `ScrollArea::show_rows`.

## States and messages

| Situation | Show |
|---|---|
| A pane with nothing, or a failed load | `empty::state(ui, icon, title, hint, extra)`; `extra` holds "Try again" |
| Backend down and no conversations | `empty::backend_down` (title, hint, command with a copy button) |
| Connection not working | The outlined `WARNING` banner: add the text to `connection_warning` in `app.rs` |
| A save or action failed | A wrapped `WARNING` label next to what failed |
| A send failed | Keep what was written, with "Send again" / "Try again" and "Discard" |
| Waiting | `MUTED_TEXT`, ending in `…` |

Keep loaded conversations on screen when the connection drops.

## Dialogs

Use `egui::Modal`. For a form, copy the profile editor (`ProfileBar::show_editor`):

- `Frame` filled `SIDEBAR`, `OUTLINE` stroke, `DIALOG_RADIUS`, margin 22.
- Width up to 420, never wider than the window less 32.
- `semibold(18.0)` title; fields scroll in a low window, buttons stay.
- A `LINE` above the buttons: destructive on the left, `Cancel` and the main action on the right.
- Close on `modal.should_close()` (Esc or a click outside), without saving.

The log-out question (`Logout::confirm`) is a smaller dialog with egui's default frame. Keep that shape only for a short yes/no question, with `Cancel` first.

## Keyboard

`UniChatApp::show` handles keys in this order, before drawing:

1. `search::keys`: does nothing while a modal is open. Otherwise it consumes Ctrl+K (egui's text fields delete with it) and focuses the search; Esc in the search clears it and leaves.
2. `leave_settings_on_escape`: Esc closes Settings unless a popup, combo box or modal is open.

While drawing:

- A search inside a dialog calls `search::escape` before the `Modal`, which would close on the same Esc.
- The mention list consumes Esc, arrows, Enter and Tab before the reply and the field see them.
- Esc cancels a reply only when no popup, emoji picker, profile editor or preview is open (`Composer::keep_reply_on_escape`).
- Enter sends; Shift+Enter breaks the line.

For a new shortcut or Esc handler: consume the key with `consume_key`, do it before whatever else would react, and yield to open popups and modals. Painted controls must show focus; most use an `ACCENT` outline.

## Accessibility

- Painted widgets have no name until you give one. Use `composer::name(ui, &response, role, name)`, or `response.widget_info` for a selected or checked state.
- For a combo box, set the label with `accesskit_node_builder`. For a field with a visible label, use `labelled_by`.
- A painted row says everything it shows (see `accessible_name` in `sidebar.rs`).
- Icon buttons use their name as the hover text.
- Tests use `get_by_label`, `get_by_role_and_label` and `get_by_label_contains`. Renaming a control breaks them, and breaks screen-reader habits.

## Narrow windows

Under 640 points (`NARROW` in `app.rs`) one pane shows at a time: the list, or else the conversation or Settings.

- A new page in the main pane needs a back button (`header::back_button`, named `Back to conversations`).
- Size from the space available, with a maximum; do not assume a width.
- Truncate or wrap long text.
- Test it with `narrow_window()` in `app/tests.rs`.

## UI text

- English, plain and short. Sentence case for titles and buttons.
- Titles and buttons have no full stop. Hints and help are full sentences.
- Use the `…` character for work in progress (`Connecting…`) and for a button that asks before acting (`Log out…`).
- Say what failed and why: `Could not load messages`, `The settings could not be saved: {error}`.
- Commands go in their own box, never between backticks.
- Lists and navigation say "conversations"; the profile editor says "chats". Match the screen you are on.

## Checklist for a new feature

- [ ] Colours, fonts and radii come from `theme.rs`; new text pairs are in the contrast test.
- [ ] It reuses a helper from [Components](#components) where one fits.
- [ ] Empty, loading and error states are covered.
- [ ] Every control has an accessible name and works from the keyboard.
- [ ] Esc and shortcuts do not take over another open layer.
- [ ] It works under 640 points wide.
- [ ] Tests find its widgets by name; `cargo test --workspace --locked`, fmt and clippy pass.
- [ ] This guide is updated if you added a token, helper or pattern.
