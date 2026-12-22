//! The whole window: opening the account, logging in, and the conversations.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{CentralPanel, Context, Frame, Margin, RichText, Ui};

use unichat_store::{Downloads, Thumbnails};

use crate::{
    accounts::{Account, Accounts},
    app::UniChatApp,
    login::LoginForm,
    notify::{Notifier, Silent},
    settings::Settings,
    theme,
};

pub(crate) struct Shell {
    ctx: Context,
    accounts: Arc<dyn Accounts>,
    /// Where the settings are kept.
    settings: Option<PathBuf>,
    screen: Screen,
    notifier: Arc<dyn Notifier>,
    /// UniChat's cache: thumbnails and the files opened.
    cache: Option<PathBuf>,
    form: LoginForm,
    /// Results of the account calls, which block and so run on other threads.
    outcomes: Receiver<Outcome>,
    outcome_sender: Sender<Outcome>,
}

enum Screen {
    /// Waiting for an account call, described for the owner.
    Waiting(&'static str),
    LogIn,
    Conversations(Box<UniChatApp>),
}

enum Outcome {
    Opened(Account),
    /// Nobody is logged in, perhaps for a reason worth telling.
    LoggedOut(Option<String>),
}

impl Shell {
    pub(crate) fn new(
        ctx: &Context,
        accounts: Arc<dyn Accounts>,
        settings: Option<PathBuf>,
    ) -> Self {
        let (outcome_sender, outcomes) = mpsc::channel();
        let shell = Self {
            ctx: ctx.clone(),
            accounts,
            settings,
            screen: Screen::Waiting("Opening your session…"),
            notifier: Arc::new(Silent),
            cache: None,
            form: LoginForm::default(),
            outcomes,
            outcome_sender,
        };
        shell.call(|accounts| match accounts.restore() {
            Ok(Some(account)) => Outcome::Opened(account),
            Ok(None) => Outcome::LoggedOut(None),
            Err(error) => Outcome::LoggedOut(Some(error)),
        });
        shell
    }

    /// Announces new messages through `notifier`.
    pub(crate) fn notifying(mut self, notifier: Arc<dyn Notifier>) -> Self {
        self.notifier = notifier;
        self
    }

    pub(crate) fn caching_in(mut self, directory: Option<PathBuf>) -> Self {
        self.cache = directory;
        self
    }

    /// Runs a blocking account call away from the interface.
    fn call(&self, call: impl FnOnce(&dyn Accounts) -> Outcome + Send + 'static) {
        let accounts = self.accounts.clone();
        let sender = self.outcome_sender.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            // Fails only once the window is gone.
            if sender.send(call(&*accounts)).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn receive(&mut self) {
        while let Ok(outcome) = self.outcomes.try_recv() {
            self.form.busy = false;
            self.form.notice = None;
            self.screen = match outcome {
                Outcome::Opened(account) => {
                    match UniChatApp::new(&self.ctx, account, Settings::load(self.settings.clone()))
                    {
                        Ok(mut app) => {
                            app.notifier = self.notifier.clone();
                            if let Some(cache) = &self.cache {
                                app.keep_pictures(Thumbnails::new(cache.join("thumbnails")));
                                app.files.store = Some(Downloads::new(cache.join("files")));
                            }
                            Screen::Conversations(Box::new(app))
                        }
                        Err(error) => self.log_in_because(Some(error.to_string())),
                    }
                }
                Outcome::LoggedOut(reason) => self.log_in_because(reason),
            };
        }
        if let Screen::Conversations(app) = &mut self.screen {
            app.receive_events();
            if app.is_signed_out() {
                app.drop_kept_data();
                self.screen = Screen::Waiting("Closing your session…");
                self.call(|accounts| {
                    let ended = "Your session ended. Log in again.";
                    Outcome::LoggedOut(Some(match accounts.forget() {
                        Ok(()) => ended.into(),
                        Err(error) => format!("{ended} {error}"),
                    }))
                });
            }
        }
    }

    fn log_in_because(&mut self, reason: Option<String>) -> Screen {
        self.form.notice = reason;
        // With no session, nothing of its conversations is kept.
        if let Some(cache) = &self.cache {
            let _ = Thumbnails::new(cache.join("thumbnails")).clear();
            let _ = Downloads::new(cache.join("files")).clear();
        }
        Screen::LogIn
    }

    fn show(&mut self, ui: &mut Ui) {
        let content = CentralPanel::default().frame(
            Frame::new()
                .fill(theme::CONTENT)
                .inner_margin(Margin::same(16)),
        );
        match &mut self.screen {
            Screen::Waiting(what) => {
                content.show(ui, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(*what).color(theme::MUTED_TEXT));
                    });
                });
            }
            Screen::LogIn => {
                let submitted = content.show(ui, |ui| self.form.show(ui)).inner;
                if let Some(credentials) = submitted {
                    self.call(move |accounts| match accounts.log_in(&credentials) {
                        Ok(account) => Outcome::Opened(account),
                        Err(error) => Outcome::LoggedOut(Some(error)),
                    });
                }
            }
            Screen::Conversations(app) => {
                app.show(ui);
                if app.wants_to_log_out() {
                    app.drop_kept_data();
                    self.screen = Screen::Waiting("Logging out…");
                    self.call(|accounts| Outcome::LoggedOut(accounts.log_out().err()));
                }
            }
        }
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, _ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests;
