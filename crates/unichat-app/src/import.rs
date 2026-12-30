//! Copying TuiMessenger's profiles, when the owner asks.

use std::{env, path::PathBuf};

use eframe::egui::{Frame, Label, Margin, RichText, Sense, Ui};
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

/// The card in Settings and what came of pressing its button.
pub(crate) struct Import {
    source: PathBuf,
    report: Vec<String>,
}

impl Import {
    pub(crate) fn new(source: PathBuf) -> Self {
        Self {
            source,
            report: Vec::new(),
        }
    }

    /// Draws it; `add` keeps the profiles and says how many were new.
    pub(crate) fn show(
        &mut self,
        ui: &mut Ui,
        add: impl FnOnce(Imported) -> (Result<usize, String>, Vec<String>),
    ) {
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
            if !self.report.is_empty() {
                settings::divider(ui);
                let margin = Margin::symmetric(14, 8);
                Frame::new().inner_margin(margin).show(ui, |ui| {
                    for line in &self.report {
                        let text = RichText::new(line)
                            .font(theme::regular(12.0))
                            .color(theme::MUTED_TEXT);
                        ui.add(Label::new(text).wrap());
                    }
                });
            }
        });
    }
}
