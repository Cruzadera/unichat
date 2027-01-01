# Add a light theme (#136)

Objective: a light theme besides the dark one, chosen in Settings. Branch: `feature/136-0-3-0-add-a-light-theme`, baseline c286a2a.
Delivery: ask-on-risk, forecast ~600 authored lines. Test runner: `cargo test --workspace --locked` (egui_kittest), fmt and clippy.

## Specs

- S1 "Settings offers \"System\", \"Light\" and \"Dark\"."
- S2 "\"System\" follows the desktop's preference."
- S3 "Changing it applies at once, without restarting."
- S4 "The choice is kept between restarts."
- S5 "Every screen is readable in both themes: log in, conversation list, profiles, timeline, composer, settings, image preview, menus and empty or error states."
- S6 "Text, links, mentions, network badges and message bubbles keep enough contrast in both."
- S7 "The dark theme looks as it does now."
- Notes: "Catppuccin Latte (MIT) is the light counterpart of the current palette; check its contrast, especially with the yellow accent."

Assumptions (not in the issue): the default choice is "System"; Linux desktops are read through the XDG settings portal
(`org.freedesktop.appearance` `color-scheme`): 1 dark, 2 light, 0 light (what GNOME reports for its light style), no portal dark.

## Tasks

- T1 (inline; S5-S7): a `Palette` per theme chosen from egui's visuals, a contrast-checked light palette, every screen using it. Done.
- T2 (inline; S1-S4): the Settings choice, its saved value and following the desktop. Done.
- T3 (inline): STYLE_GUIDE, README and CHANGELOG. Done.

One commit, 2f32f16, holds the three: the colour call sites and the choice share files.

## Log

- L1 2027-01-01 user request: "/issue-dev 136 Develop this issue with Organic Driven Development (ODD). The owner authorized local implementation of this issue by launching it." Issue #136 read from the local issue file.
- Exploration: winit 0.30 reports no system theme on X11 and only the app's own on Wayland, so egui cannot follow the desktop by itself. #125 is already merged, so there is no open proposal to add the light theme to. Desktop here: KDE Wayland, portal answers 1.
- 2027-01-01 evidence: the new tests failed before the code (missing `appearance`, `ThemeChoice`); the contrast test then found the accent at 4.44 on a mention and 4.10 on a chosen option in light, both fixed. `cargo test --workspace --locked` passes (274 app tests); `fmt` and `clippy -D warnings` pass with Rust 1.98 in a container.
- 2027-01-01 evidence: screens rendered headlessly with invented data from the baseline and this change. In dark, 12 screens are identical pixel for pixel except Settings (and its list and dialog), which now has the Appearance card. Light checked by eye: list, chat, mentions, menu, preview, profile, settings, combo, log-out dialog, location, log in, backend down, welcome and QR.
- 2027-01-01 evidence: the portal listener answered "dark" from the real KDE portal and followed a fake portal on a private bus through light, dark, light, dark. That check is not committed.
- Two app tests now open the log-out question as a screen reader does: the new card pushed its button below their window.
- Risk: none (a new optional `theme` key in settings.conf, written only once changed; shared drawing code checked by the dark comparison). As with the earlier newer keys, an older UniChat would take a file with `theme=` for a damaged one.
- Not tried: the real window on a light desktop.
- 2027-01-01 the owner chose "Push, PR y merge". `main` had gained voice notes (#127) and link previews (#144): merged, and their cards use the palette. 295 app tests, `fmt` and `clippy -D warnings` (Rust 1.98) pass; a dark timeline with both cards is identical pixel for pixel to `main`, and the light one was checked by eye.
