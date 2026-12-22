# Flatpak evaluation

- Issue: #41. Date: 2026-12-22.
- Recommendation: feasible, but not yet. Keep the RPM as the way to install; return to Flatpak after validation against a real backend (#73).

## What was tried

`packaging/flatpak/io.github.cruzadera.UniChat.yml`, on the Freedesktop 26.08 runtime with the `rust-stable` extension:

```sh
flatpak run org.flatpak.Builder --force-clean <build-dir> packaging/flatpak/io.github.cruzadera.UniChat.yml
```

It builds the committed files without code changes. Inside the sandbox `unichat --help` runs, and the libraries loaded while running (Wayland, X11, xkbcommon, EGL, GL, D-Bus) and `fc-match` and `xdg-open` are present. The window was not opened in the sandbox, so nothing below about behaviour has been observed; it comes from the manifest and from reading the code of the libraries used.

## Permissions and their cost

| Permission | For | Cost |
| --- | --- | --- |
| `--share=network` | The backend on 127.0.0.1 | Flatpak cannot grant loopback alone: the app gets the whole network. |
| `--talk-name=org.freedesktop.secrets` | Keeping the session | Gives access to every unlocked secret of the user, not only UniChat's. The secret portal would be narrower, at the price of another storage path in `unichat-store`. |
| `--talk-name=org.freedesktop.Notifications` | Notifications | Small. |
| `--talk-name=org.kde.StatusNotifierWatcher` | Tray | Small. |

No filesystem permission is needed: choosing and opening files go through portals. The backend itself stays outside the sandbox.

## Integration

- **Application ID:** UniChat calls its window `unichat`, while Flatpak needs the desktop file named `io.github.cruzadera.UniChat`. Under Wayland the panel would not match the window to its icon. `APP_ID` has to take the long name, for every kind of package.
- **Single instance and tray:** both libraries have a Flatpak path.
- **Start at login:** goes through the background portal, which may ask the user.
- **Existing setup:** settings, profiles and caches move to `~/.var/app/io.github.cruzadera.UniChat`, so those of a native install are not seen.

## Before publishing

- Use the long application ID in the code.
- List the crate sources in the manifest, so the build needs no network.
- Add AppStream metadata and the licenses of bundled crates and fonts.
- Try the window, secret store, file dialogs, tray and notifications inside the sandbox.
