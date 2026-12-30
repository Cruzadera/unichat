# Changelog

What changes for someone using UniChat. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Every attachment has a Download button, also the ones UniChat does not open. The save dialog starts in the last folder used, and saved files are never executable.
- Clicking a picture or sticker shows it larger, from the original file, with a button to download it.
- Ctrl+V in the message field attaches the screenshot or the copied image files in the clipboard, with a preview before they are sent.
- Notification sounds, with a different one for mentions and replies to you, each of which can be UniChat's, the system's or none, and be previewed. Group messages can be kept quiet unless they address you.
- Clicking a notification opens its chat at that message, and reading the chat removes it. It shows the chat's picture and, in groups, who wrote.
- A setting to announce a chat once and then keep it quiet for 10 minutes.
- Typing `@` in a group lists its members, searched by name or, on WhatsApp, by phone number. The one chosen is mentioned on WhatsApp or Telegram.
- Mentions in messages are highlighted by name instead of being links.
- The open conversation has a header with its picture, name, network and whether it is a group; who is typing shows there.
- Ctrl+K goes to the conversation search from anywhere, Esc clears it and leaves, and a button clears it.
- Profiles can also be created and edited from Settings.

### Changed

- Chats with something unread stand out with a bold name and a highlighted time, and muted and pinned chats show an icon.
- Settings opens from a gear button, and the connection is mentioned only when something is wrong.
- The search field and the profile chips are rounded, and the chosen profile is outlined in yellow.
- In Settings, importing the profiles of TuiMessenger is with the other profile options.
- Messages take less room: the time sits at the end of the last line, the sender's name is inside the bubble in a colour of their own, messages of one person stay together, bubbles stay narrow in wide windows and dates are centred pills.
- Messages are written in one rounded bar with buttons to attach, pick an emoji and send; its hint no longer wraps in a narrow window.
- Log out moved to Settings, under Account, and asks before ending the session.
- Several messages of a chat within 5 seconds are announced once.

## [0.1.0] - 2026-12-22

The first release. UniChat needs a TuiMessenger backend on the same computer.

### Added

- WhatsApp and Telegram conversations in one list, through a Matrix backend, with unread counts and search by name.
- Reading history, and sending text, replies, reactions and files.
- Pictures in the conversation, and opening attachments through the desktop.
- Stickers, voice notes with their duration, and WhatsApp polls as text.
- The pinned messages of a conversation above it, when the backend lists them.
- Profiles that choose which conversations are shown, and pinned conversations.
- Desktop notifications, and a tray icon with the number of chats waiting.
- Choosing whether to send read receipts and typing notices.
- Starting at login, off until turned on.
- An RPM for Fedora and an AppImage for other distributions, with the licenses of what is built in.
- Importing the profiles of TuiMessenger.
- When the backend cannot be reached, how to start it.
- A script that shows the app icon when running from a checkout.

### Known limits

- Tried with real accounts by one person, on Fedora KDE Plasma. Sending to Telegram was not tried.
- Moving stickers are files, polls cannot be voted on, and pinned messages need a backend that lists them.
- Messages cannot be edited or deleted from UniChat.
- Video and audio are not played in the window, and files cannot be dragged onto it under Wayland.
