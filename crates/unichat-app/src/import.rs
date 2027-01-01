//! Copying TuiMessenger's profiles, or moving its accounts, when the owner
//! asks.

use std::{env, path::PathBuf};

use eframe::egui::{Button, Context, Frame, Id, Label, Margin, Modal, RichText, Sense, Ui};
use unichat_store::Imported;

use crate::{settings, theme};

/// TuiMessenger's settings file, found the way it finds it.
pub(crate) fn source() -> Option<PathBuf> {
    if let Some(path) = env::var_os("TUIMESSENGER_CONFIG").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let config = env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?;
    Some(config.join("tuimessenger").join("tuimessenger.yaml"))
}

/// The card in Settings and what came of pressing its buttons.
pub(crate) struct Import {
    source: PathBuf,
    report: Vec<String>,
    /// Its accounts can be moved to UniChat's backend.
    movable: bool,
    /// The question about moving them is open.
    asking: bool,
}

impl Import {
    pub(crate) fn new(source: PathBuf, movable: bool) -> Self {
        Self {
            source,
            report: Vec::new(),
            movable,
            asking: false,
        }
    }

    /// Drops the question without an answer.
    pub(crate) fn close(&mut self) {
        self.asking = false;
    }

    /// The question; true once the owner answers that the accounts are to move.
    pub(crate) fn confirm(&mut self, ctx: &Context) -> bool {
        let colors = theme::colors(&ctx.global_style().visuals);
        if !self.asking {
            return false;
        }
        let (mut confirmed, mut cancel) = (false, false);
        let modal = Modal::new(Id::unique("move from TuiMessenger")).show(ctx, |ui| {
            ui.set_width(340.0);
            ui.heading("Move from TuiMessenger?");
            ui.label(
                "Its WhatsApp and Telegram accounts move to UniChat's backend; Slack, \
                 Instagram and other accounts do not. TuiMessenger's service is stopped and \
                 turned off, and its data is set aside as a backup.",
            );
            ui.add_space(4.0);
            ui.label(
                "Accounts already in UniChat's backend are replaced. Close TuiMessenger first.",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                let text = RichText::new("Move").color(colors.on_accent);
                confirmed = ui.add(Button::new(text).fill(colors.warning)).clicked();
            });
        });
        if confirmed || cancel || modal.should_close() {
            self.asking = false;
        }
        confirmed
    }

    /// Draws it; `add` keeps the profiles and says how many were new.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        add: impl FnOnce(Imported) -> (Result<usize, String>, Vec<String>),
    ) {
        let colors = theme::colors(ui.visuals());
        settings::card(ui, "TuiMessenger", |ui| {
            let mut pressed = false;
            let title = ("Copy its profiles", settings::Titled::ByItself);
            let help = ["Its settings file is only read."];
            settings::row(ui, title, &help, 200.0, Sense::hover(), |ui| {
                pressed = ui.button("Import from TuiMessenger").clicked();
            });
            if pressed {
                self.report = match unichat_store::read_profiles(&self.source) {
                    Ok(imported) => {
                        let found = imported.profiles.len();
                        let (added, mut left_out) = add(imported);
                        let summary = match added {
                            Ok(added) => format!("{added} of {found} profiles added."),
                            Err(error) => format!("Nothing was imported: {error}."),
                        };
                        left_out.insert(0, summary);
                        left_out
                    }
                    Err(error) => vec![format!("Nothing was imported: {error}.")],
                };
            }
            if self.movable {
                settings::divider(ui);
                let title = ("Move its accounts", settings::Titled::ByItself);
                let help = ["To UniChat's backend, keeping a backup of its data."];
                settings::row(ui, title, &help, 200.0, Sense::hover(), |ui| {
                    self.asking |= ui.button("Move accounts…").clicked();
                });
            }
            if !self.report.is_empty() {
                settings::divider(ui);
                let margin = Margin::symmetric(14, 8);
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    for line in &self.report {
                        let text = RichText::new(line)
                            .font(theme::regular(12.0))
                            .color(colors.muted_text);
                        ui.add(Label::new(text).wrap());
                    }
                });
            }
        });
    }
}
