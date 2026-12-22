# fastframe and egui on Wayland

- Issue: #7 (M0 / 07)
- Date: 2026-12-22
- Result: a native Wayland window renders correctly.

## What was run

- Fedora 45, KDE Plasma, Rust 1.100.1.
- eframe 0.38.1 with the glow renderer; `fastframe-fonts` and `fastframe-text` v0.20.0.
- The `unichat` binary with its synthetic backend, started without `DISPLAY` so that it could not fall back to X11. No messaging backend was started.

The window was captured from inside the application at 1100x720. Text, accents, badges, search, and selection were drawn as intended.

## Constraints for the app crate

- fastframe is not on crates.io. Pin every fastframe crate to the same Git tag.
- fastframe v0.20.0 needs Rust 1.98 or later and egui 0.38.
- `eframe/__screenshot` with `EFRAME_SCREENSHOT_TO` saved a fully transparent image here, although the window was drawn. Use `Context::request_screenshot` instead.
- `fastframe-fonts` embeds the Inter font under OFL-1.1, and egui embeds its default fonts under their own licenses. Binary releases must include those notices.

## Not covered

Fractional scaling, several monitors, input methods, X11, other compositors, and the remaining fastframe crates.
