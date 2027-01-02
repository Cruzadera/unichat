# UniChat style guide

Follow this when you change the interface: reuse the tokens and helpers below, so that a new feature looks and behaves like the rest of the app. Paths are relative to `crates/unichat-app/src`.

## Principles

- A dark theme, Catppuccin Mocha, and a light one, Catppuccin Latte, both with a yellow accent. Check a change in both.
- Colours, fonts and shared radii come from `theme.rs`. Icons come from `icons.rs`.
- Every control has an accessible name. Tests find controls by it.
- Warnings appear only when something is wrong. Nothing announces that all is well.
- What works with the pointer today (right-click menus, drag and drop) keeps working.

## Colour

Use these names, never raw hex values. Take the palette of what you draw in with `theme::colors(ui.visuals())`, then `colors.text` and so on: it follows the theme chosen in Settings. Do not keep a colour from one frame to the next.

| Token | Dark | Light | Use |
|---|---|---|---|
| `sidebar` | `#181825` | `#e6e9ef` | Sidebar, header bars, dialogs, menus, login card |
| `content` | `#1e1e2e` | `#eff1f5` | Main pane |
| `field` | `#313244` | `#ffffff` | Text fields, composer bar, settings cards |
| `hovered` | `#252536` | `#dfe2ea` | Row or chip under the pointer |
| `selected` | `#313244` | `#d8dce6` | Selected row |
| `text` | `#cdd6f4` | `#4c4f69` | Main text |
| `muted_text` | `#a6adc8` | `#5a5d75` | Hints, times, secondary lines |
| `accent` | `#f9e2af` | `#7f4b00` | Primary action, focus, links, unread |
| `warning` | `#fab387` | `#ab2f0a` | Errors, warnings, destructive actions |
| `map_pin` | `#f38ba8` | `#d20f39` | The pin of a shared location, edged with `on_accent` |
| `on_accent` | `#11111b` | `#ffffff` | Text and icons on `accent` and `warning` |
| `incoming` / `outgoing` | `#313244` / `#454142` | `#ffffff` / `#fbedcf` | Bubbles |
| `quote_incoming` / `quote_outgoing` | `#1e1e2e` / `#313244` | `#eff1f5` / `#ffffff` | Quote inside a bubble |
| `avatar` | `#45475a` | `#ccd0da` | Initials circle, muted unread count |
| `line` | `#313244` | `#ccd0da` | Line under a header, above dialog buttons |
| `outline` | `#45475a` | `#bcc0cc` | Unselected chip, card divider, command box |
| `key_edge` | `#585b70` | `#9ca0b0` | Keycap, empty checkbox, edge of a hovered button in a card |
| `control_hovered` | `#45475a` | `#d5d9e3` | Hovered icon button, buttons inside cards |
| `chip_selected` | `#454142` | `#fbedcf` | Selected chip |
| `pill` | `#313244` | `#dce0e8` | Date pill |
| `code_box` | `#11111b` | `#dce0e8` | Command to copy |

The light accent is not Latte's yellow, which cannot be read on a light background: it is darkened to an amber. The image preview is on black, so it is drawn with the dark theme's style in both.

- `colors.sender(name)` gives each person a stable colour.
- `theme::network_icon(network)` gives the network's icon for the badge on a conversation's picture, or `None`. The icons keep their brand's colours, not the palette's ([license decision](docs/license-decision.md)).
- `theme::install` also styles what egui draws by itself (menus, popups, plain buttons).

**Contrast.** Text needs a ratio of at least 4.5 on its background. The test `every_text_can_be_read_on_what_it_is_drawn_on` in `theme.rs` lists the pairs and checks them in both themes. When you draw text in a new combination, add the pair there.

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

Settings card titles are `bold(12.0)` in `accent`.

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
| Main action with text | `Button` filled `accent`, text `on_accent` | Save, Log in |
| Confirm a destructive action | `Button` filled `warning`, text `on_accent` | Log out |
| Start a destructive action | Plain button, text `warning` | Delete profile, Log out… |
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
| Connection not working | The outlined `warning` banner: add the text to `connection_warning` in `app.rs` |
| A save or action failed | A wrapped `warning` label next to what failed |
| A send failed | Keep what was written, with "Send again" / "Try again" and "Discard" |
| Waiting | `muted_text`, ending in `…` |

Keep loaded conversations on screen when the connection drops.

## Dialogs

Use `egui::Modal`. For a form, copy the profile editor (`ProfileBar::show_editor`):

- `Frame` filled `sidebar`, `outline` stroke, `DIALOG_RADIUS`, margin 22.
- Width up to 420, never wider than the window less 32.
- `semibold(18.0)` title; fields scroll in a low window, buttons stay.
- A `line` above the buttons: destructive on the left, `Cancel` and the main action on the right.
- Close on `modal.should_close()` (Esc or a click outside), without saving.

The log-out question (`Logout::confirm`) is a smaller dialog with egui's default frame. Keep that shape only for a short yes/no question, with `Cancel` first.

## Keyboard

`UniChatApp::show` handles keys in this order, before drawing:

1. `search::keys`: does nothing while a modal is open. Otherwise it consumes Ctrl+K (egui's text fields delete with it) and focuses the search; Esc in the search clears it and leaves.
2. `leave_settings_on_escape`: Esc closes Settings unless a popup, combo box or modal is open.

While drawing:

- A search inside a dialog calls `search::escape` before the `Modal`, which would close on the same Esc.
- The mention list consumes Esc, arrows, Enter and Tab before the reply and the field see them.
- Esc cancels a reply only when no popup, emoji picker, profile editor, preview or forward dialog is open (`Composer::keep_reply_on_escape`).
- Enter sends; Shift+Enter breaks the line.

For a new shortcut or Esc handler: consume the key with `consume_key`, do it before whatever else would react, and yield to open popups and modals. Painted controls must show focus; most use an `accent` outline.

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
