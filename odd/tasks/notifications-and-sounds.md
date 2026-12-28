# Notifications and sounds like ZapFast (#118)

Branch `feature/118-play-sounds-and-show-notifications-the-w`, one PR to `main`. Runner: `cargo test`. Reference: ZapFast `src/notify.rs` (MIT; its sounds are GPL-2.0 and are not copied).

## Specs

- S1: "A new message notifies when the window is hidden, unfocused or showing another chat." Muted chats, hidden profiles and "Show message text" keep working as today. With notifications disabled, nothing is shown or played.
- S2: "It plays a message sound. Mentions of us and replies to us use a different alert sound." Own sounds; UniChat plays them itself (the desktop stays silent for replaced notifications on KDE Plasma).
- S3: "The notification shows the chat picture, the sender and the message." In groups the body is `Sender: message`.
- S4: "Clicking it raises the window and opens that chat at the announced message."
- S5: "Reading the chat removes its notification."
- S6: "Several messages in quick succession make one sound and one banner" (5 s per chat). Mentions and replies to us get through, held back only by another just before.
- S7: "Settings: message sound, mention sound (bundled, system default or none), sounds for group messages, and limiting repeat notifications per chat (one, then quiet for 10 minutes). Sounds can be previewed." Group sounds off: only mentions and replies sound. Reading a chat resets its limit.
- S8: "Report where the backend cannot support a behaviour (for example, detecting mentions)."
- S9: "Synthetic cases cover when a notification and each sound are emitted or suppressed."

## Tasks

- T1 (S1, S2, S6, S7): core alert policy (throttle, sound choice), done, inline, c27185b.
- T2 (S2, S3): backend says group and mention/reply to owner, done, inline, c27185b.
- T3 (S3, S5, S7, S9): app settings, announcing, clearing on read, done, inline, c27185b.
- T4 (S2, S3, S4, S5): desktop delivery, sound playback, picture, click, done, inline, c27185b.
- T5 (S8): CHANGELOG, README, limitations, done, inline, c27185b.

## Log

- L1 (user): `/issue-dev 118`.
- L2: decision: sounds are played with `pw-play`/`paplay`, not with an audio library, so the build gains no ALSA dependency.
- L3: decision: group = not (one hero and at most 3 joined members), the same rule TuiMessenger uses.
- L4: RED seen for core alerts (unresolved imports), backend (missing fields) and app cases; GREEN `cargo test`: 289 passed, 0 failed. `cargo clippy -D warnings` and `cargo fmt --check` clean (1.100.1; CI pins 1.98).
- L5: not verified on a real desktop: banner, sound, picture and click on KDE Plasma.
- L6: Risk: item 5 (new runtime command and RPM Recommends).
- L7: independent verifier: no blocker; fixed mention/plain replacement, stacked mentions, marked-unread not withdrawing, limit change not applying, paplay fallback. Kept: 32 followed chats, banners left on quit. Group rule confirmed against TuiMessenger `summarize`, which leaves bots out of heroes.
