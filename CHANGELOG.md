# Changelog

What changes for someone using UniChat. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Forward a message from its menu or the button beside it: choose one or more chats, searching by name, and it is sent to each, also between WhatsApp and Telegram. Files go without being saved first, WhatsApp marks the copy as forwarded, and UniChat names each chat that did not get it.
- Videos play inside UniChat, with sound, play and pause, seeking, volume and full screen, and no other application is opened. It needs `ffmpeg`, which the Fedora package now recommends; with Fedora's own, HEVC videos cannot be played and can still be downloaded.
- A light theme. **Theme** in Settings is **System**, **Light** or **Dark**; System, the default, follows your desktop, so on a light desktop UniChat is now light.
- Voice notes and audio play in their message, with play and pause, a progress line you can move, and 1x, 1.5x and 2x. One plays at a time, and no other application is opened. The Fedora package now recommends `pulseaudio-utils` for it.
- A message with a link shows a card with the page's title, description and picture, when WhatsApp or Telegram attached them; clicking it opens the link. UniChat visits no website for this, so links sent from UniChat have no card.
- You can edit your own text messages on WhatsApp and Telegram, from their menu, the button beside them or the Up arrow in an empty field. An edit the network refuses is reported, the original text stays and yours is not lost. WhatsApp only takes edits for 15 minutes.
- Shared locations show as a card with a pin, the place's name and address, and the map picture WhatsApp sends with them; a click opens the place in OpenStreetMap. The chat list and notifications say it is a location, not its coordinates. UniChat never fetches maps, so Telegram locations show no real map.

### Changed

- A conversation's picture carries the WhatsApp or Telegram icon instead of the `WA` or `TG` letters.
- The text under **Send read receipts** in Settings says what happens on your phone, that your privacy settings in WhatsApp and Telegram still apply, and where people can see that you read their messages.

### Removed

- The TuiMessenger settings: moving its accounts to UniChat's backend and importing its profiles. The connect screen no longer mentions it. Connecting to a backend that you run yourself works as before.

## [0.2.0] - 2027-01-01

The Fedora package now brings UniChat's own backend, so nothing else has to be installed. The AppImage still needs a separate backend on the same computer. If you upgrade from 0.1.0, UniChat keeps using TuiMessenger until you move your accounts from Settings.

### Added

- Settings has a "Connected accounts" section with the status of WhatsApp and Telegram, and disconnects either account after asking. Under its advanced options you can save your own Telegram app keys, which are used instead of UniChat's; UniChat restarts its backend to use them.
- Telegram and WhatsApp are connected from UniChat, by scanning a QR code or with a phone number and a code, including Telegram's two-step verification password. A welcome screen offers it on a new installation, and Settings at any time. The Fedora package carries UniChat's Telegram app keys, so scanning the code is enough.
- The Fedora package includes UniChat's own backend for WhatsApp and Telegram, and opening UniChat is enough to use it: it starts the backend's service and logs in with a password it makes up and keeps in the keyring. It restarts the backend after an update, and warns when it does not start or is not compatible.
- With the Fedora package, Settings can move TuiMessenger's WhatsApp and Telegram accounts to UniChat's backend. It asks first, keeps the old data as a backup, turns TuiMessenger's service off, and leaves it as it was if the move fails.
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
- Settings closes with its close button or Esc.
- In a window narrower than 640 points, the list, a conversation or Settings is shown alone, with a button back to the conversations.
- The chats of a profile can be searched while editing it.
- The command that starts the backend can be copied.
- The password can be shown while logging in.

### Changed

- The login form suggests the address of UniChat's own backend, and the offline screen no longer asks you to start TuiMessenger.
- Chats with something unread stand out with a bold name and a highlighted time, and muted and pinned chats show an icon.
- Settings opens from a gear button, and the connection is mentioned only when something is wrong.
- The search field and the profile chips are rounded, and the chosen profile is outlined in yellow.
- Settings is a centred column of cards, with switches instead of checkboxes; importing the profiles of TuiMessenger has its own card, under the profiles.
- The profile dialog is roomier: networks are chips, chats show their picture and how many are chosen, and Save stands out.
- Empty and failed states have an icon, a title and a hint. When the backend is not running and nothing is loaded, the main pane says how to start it.
- The login form is a card with the app's icon, and starts in its first empty field.
- The Settings button is a toothed gear.
- Messages take less room: the time sits at the end of the last line, the sender's name is inside the bubble in a colour of their own, messages of one person stay together, bubbles stay narrow in wide windows and dates are centred pills.
- Messages are written in one rounded bar with buttons to attach, pick an emoji and send; its hint no longer wraps in a narrow window.
- Log out moved to Settings, under Account, and asks before ending the session.
- Several messages of a chat within 5 seconds are announced once.

### Known limits

- The AppImage includes no backend: log in to one of yours.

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
