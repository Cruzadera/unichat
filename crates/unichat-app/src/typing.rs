//! Who is writing, as ZapFast shows it, and telling others that the owner is.

use eframe::egui::{Role, Sense, Ui, WidgetInfo, pos2, vec2};
use unichat_core::ConversationId;

use crate::theme;

/// The writing is taken back after this long without a keystroke.
const PAUSE: f64 = 4.0;
/// A notice lasts about half a minute, so writing that goes on repeats it.
const REPEAT: f64 = 20.0;
const DOT: f32 = 3.0;
const GAP: f32 = 5.0;
const LIFT: f32 = 3.0;

/// What to say about `names` writing in the conversation called
/// `conversation`; nothing when nobody is. Its only other person needs no name.
pub(crate) fn line(names: &[String], conversation: &str) -> Option<String> {
    match names {
        [] => None,
        [one] if one == conversation => Some("typing…".into()),
        [one] => Some(format!("{one} is typing…")),
        [rest @ .., last] => Some(format!("{} and {last} are typing…", rest.join(", "))),
    }
}

/// Three dots that hop in turn.
pub(crate) fn dots(ui: &mut Ui) {
    let colors = theme::colors(ui.visuals());
    let size = vec2(DOT * 6.0 + GAP * 2.0 + 20.0, DOT * 2.0 + LIFT + 14.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, "Typing indicator"));
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label("Typing indicator"));
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, 10.0, colors.selected);
    let time = ui.input(|input| input.time);
    for index in 0..3_u8 {
        let wave = time * std::f64::consts::TAU / 1.2 - f64::from(index) * 0.9;
        let center = pos2(
            rect.left() + 10.0 + DOT + (DOT * 2.0 + GAP) * f32::from(index),
            rect.bottom() - 7.0 - DOT - wave.sin().max(0.0) as f32 * LIFT,
        );
        ui.painter().circle_filled(center, DOT, colors.muted_text);
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(100));
}

/// The notice that is out: where, and when the owner last wrote and it was told.
#[derive(Default)]
pub(crate) struct Writing(Option<Notice>);

struct Notice {
    conversation: ConversationId,
    wrote: f64,
    told: f64,
}

impl Writing {
    /// Follows the writing at time `now`: `open` is the conversation that can
    /// be written in, `wrote` whether a key changed its text. `tell` is called
    /// with what the others must learn.
    pub(crate) fn follow(
        &mut self,
        now: f64,
        open: Option<&ConversationId>,
        wrote: bool,
        mut tell: impl FnMut(&ConversationId, bool),
    ) {
        if let Some(notice) = &self.0
            && (open != Some(&notice.conversation) || (!wrote && now - notice.wrote >= PAUSE))
        {
            tell(&notice.conversation, false);
            self.0 = None;
        }
        let Some(open) = open.filter(|_| wrote) else {
            return;
        };
        let due = |notice: &Notice| now - notice.told >= REPEAT;
        let told = match &self.0 {
            Some(notice) if !due(notice) => notice.told,
            _ => {
                tell(open, true);
                now
            }
        };
        self.0 = Some(Notice {
            conversation: open.clone(),
            wrote: now,
            told,
        });
    }

    /// Takes the notice back, as sending what was written does.
    pub(crate) fn stop(&mut self, mut tell: impl FnMut(&ConversationId, bool)) {
        if let Some(notice) = self.0.take() {
            tell(&notice.conversation, false);
        }
    }

    /// How long until a pause would take the notice back.
    pub(crate) fn pauses_in(&self, now: f64) -> Option<f64> {
        let notice = self.0.as_ref()?;
        Some((notice.wrote + PAUSE - now).max(0.0))
    }
}
