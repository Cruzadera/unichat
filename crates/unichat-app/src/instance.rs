//! One running window per user: a second launch brings the first forward.

use std::sync::{Arc, OnceLock};

use eframe::egui::{Context, UserAttentionType, ViewportCommand};
use fastframe_instance::{Claim, Guard, Slot};

/// The window's Wayland id and the name of the desktop entry.
pub(crate) const APP_ID: &str = "unichat";
const SHOW: &str = "show";

/// The window of the running copy, once there is one.
pub(crate) type Window = Arc<OnceLock<Context>>;

/// What a launch is to do.
pub(crate) enum Launch {
    /// Open the window. The guard lasts as long as the process.
    Open(Option<Guard>),
    /// Another copy is running and has been asked to show itself.
    Leave,
}

pub(crate) fn claim(slot: &Slot, window: Window) -> Launch {
    let claim = slot.claim(SHOW, move |request| {
        (request == SHOW).then(|| {
            // A launch during start-up finds the window about to appear.
            if let Some(ctx) = window.get() {
                show(ctx);
            }
            "ok".to_owned()
        })
    });
    match claim {
        Claim::First(guard) => Launch::Open(Some(guard)),
        Claim::Running(_) | Claim::Declined | Claim::Unanswered => Launch::Leave,
        // A case a later release adds: better two windows than none.
        _ => Launch::Open(None),
    }
}

pub(crate) fn show(ctx: &Context) {
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    // Wayland does not let a window take the focus by itself.
    ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(
        UserAttentionType::Informational,
    ));
    ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = include_str!("../../../packaging/unichat.desktop");

    #[test]
    fn a_second_launch_leaves_and_the_first_copy_is_asked_to_show() {
        let directory =
            std::env::temp_dir().join(format!("unichat-instance-{}", std::process::id()));
        let slot = Slot::at(&directory, APP_ID);
        let window = Window::default();
        let ctx = Context::default();
        window.set(ctx.clone()).unwrap();
        let first = claim(&slot, window);
        assert!(matches!(first, Launch::Open(Some(_))));
        let second = claim(&slot, Window::default());
        assert!(matches!(second, Launch::Leave));
        let mut output = ctx.run_ui(Default::default(), |_| {});
        // Nothing uploads textures here.
        output.textures_delta.clear();
        let commands = output.viewport_output.remove(&ctx.viewport_id()).unwrap();
        assert!(commands.commands.contains(&ViewportCommand::Focus));
        drop(first);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_desktop_entry_names_the_window() {
        for line in [
            format!("Exec={APP_ID}"),
            format!("Icon={APP_ID}"),
            format!("StartupWMClass={APP_ID}"),
        ] {
            assert!(ENTRY.lines().any(|l| l == line), "{line}");
        }
    }
}
