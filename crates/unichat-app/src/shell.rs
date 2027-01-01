//! The whole window: opening the account, logging in, and the conversations.

use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use eframe::egui::{
    CentralPanel, Context, Frame, Margin, RichText, SystemTheme, Theme, Ui, ViewportCommand,
};

use unichat_store::{Downloads, Thumbnails};

use crate::{
    accounts::{Account, Accounts},
    app::UniChatApp,
    appearance::DesktopTheme,
    login::{Asked as LoginAsked, LoginForm},
    notify::{Notifier, Silent},
    settings::{Settings, ThemeChoice},
    startup::LoginEntry,
    theme,
    tray::{Asked, Tray},
};

pub(crate) struct Shell {
    ctx: Context,
    accounts: Arc<dyn Accounts>,
    /// Where the settings are kept.
    settings: Option<PathBuf>,
    screen: Screen,
    notifier: Arc<dyn Notifier>,
    pub(crate) tray: Option<Box<dyn Tray>>,
    /// The theme chosen in Settings, kept for when no conversations are open.
    theme: ThemeChoice,
    desktop: DesktopTheme,
    /// What the window's own frame was last told.
    decorated: Option<Theme>,
    /// What the tray was last told.
    badge: usize,
    /// Where starting at login is turned on and off.
    login_entry: Option<Arc<dyn LoginEntry>>,
    /// Started at login, and the profile for that not yet shown.
    at_login: bool,
    /// Where profiles can be imported from.
    import: Option<PathBuf>,
    /// UniChat's cache: thumbnails and the files opened.
    cache: Option<PathBuf>,
    form: LoginForm,
    /// TuiMessenger is being moved, which is not to be cut short.
    moving: bool,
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
    LoggedOut {
        reason: Option<String>,
        /// UniChat has a backend of its own to offer.
        own_backend: bool,
    },
}

/// Back to the account of before, to tell why TuiMessenger was not moved.
fn reopened(accounts: &dyn Accounts, reason: String) -> Outcome {
    match accounts.restore() {
        Ok(Some(mut account)) => {
            account.notice = Some(match account.notice {
                Some(notice) => format!("{reason} {notice}"),
                None => reason,
            });
            Outcome::Opened(account)
        }
        Ok(None) => logged_out(accounts, Some(reason)),
        Err(error) => logged_out(accounts, Some(format!("{reason} {error}"))),
    }
}

/// Blocks, so it is made away from the interface.
fn logged_out(accounts: &dyn Accounts, reason: Option<String>) -> Outcome {
    Outcome::LoggedOut {
        reason,
        own_backend: accounts.offers_own_backend(),
    }
}

impl Shell {
    pub(crate) fn new(
        ctx: &Context,
        accounts: Arc<dyn Accounts>,
        settings: Option<PathBuf>,
    ) -> Self {
        let (outcome_sender, outcomes) = mpsc::channel();
        let theme = Settings::load(settings.clone()).theme;
        let mut shell = Self {
            ctx: ctx.clone(),
            accounts,
            settings,
            theme,
            desktop: DesktopTheme::default(),
            decorated: None,
            screen: Screen::Waiting("Opening your session…"),
            notifier: Arc::new(Silent),
            tray: None,
            badge: 0,
            login_entry: None,
            at_login: false,
            import: None,
            cache: None,
            form: LoginForm::default(),
            moving: false,
            outcomes,
            outcome_sender,
        };
        shell.call(|accounts| match accounts.restore() {
            Ok(Some(account)) => Outcome::Opened(account),
            Ok(None) => logged_out(accounts, None),
            Err(error) => logged_out(accounts, Some(error)),
        });
        shell.apply_theme();
        shell
    }

    /// Takes what "System" stands for from `desktop`.
    pub(crate) fn following(mut self, desktop: DesktopTheme) -> Self {
        self.desktop = desktop;
        self.apply_theme();
        self
    }

    /// Draws in the theme chosen, from the next frame on.
    fn apply_theme(&mut self) {
        if let Screen::Conversations(app) = &self.screen {
            self.theme = app.theme_choice();
        }
        let theme = match self.theme {
            ThemeChoice::System => self.desktop.get(),
            ThemeChoice::Light => Theme::Light,
            ThemeChoice::Dark => Theme::Dark,
        };
        if self.ctx.theme() != theme {
            self.ctx.set_theme(theme);
            self.ctx.request_repaint();
        }
        if self.decorated.replace(theme) != Some(theme) {
            let decorations = match theme {
                Theme::Light => SystemTheme::Light,
                Theme::Dark => SystemTheme::Dark,
            };
            self.ctx
                .send_viewport_cmd(ViewportCommand::SetTheme(decorations));
        }
    }

    /// Announces new messages through `notifier`.
    pub(crate) fn notifying(mut self, notifier: Arc<dyn Notifier>) -> Self {
        self.notifier = notifier;
        self
    }

    /// Puts the unread count on `tray`.
    pub(crate) fn with_tray(mut self, tray: Option<impl Tray + 'static>) -> Self {
        self.tray = tray.map(|tray| Box::new(tray) as Box<dyn Tray>);
        self
    }

    /// Offers starting at login through `entry`; `at_login` when this launch
    /// is one.
    pub(crate) fn starting_with(
        mut self,
        entry: Option<Arc<dyn LoginEntry>>,
        at_login: bool,
    ) -> Self {
        self.login_entry = entry;
        self.at_login = at_login;
        self
    }

    /// Offers copying the profiles of `source`.
    pub(crate) fn importing_from(mut self, source: Option<PathBuf>) -> Self {
        self.import = source;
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

    /// Restarts the backend under the open conversations, and tells `done`.
    fn restart_backend(&self, done: Sender<Result<(), String>>) {
        let accounts = self.accounts.clone();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            // Fails only once nobody waits for it.
            if done.send(accounts.restart_backend()).is_ok() {
                ctx.request_repaint();
            }
        });
    }

    fn receive(&mut self) {
        if self.moving && self.ctx.input(|input| input.viewport().close_requested()) {
            self.ctx.send_viewport_cmd(ViewportCommand::CancelClose);
        }
        while let Ok(outcome) = self.outcomes.try_recv() {
            self.moving = false;
            self.form.busy = false;
            self.form.notice = None;
            self.screen = match outcome {
                Outcome::Opened(account) => {
                    match UniChatApp::new(&self.ctx, account, Settings::load(self.settings.clone()))
                    {
                        Ok(mut app) => {
                            app.notifier = self.notifier.clone();
                            if let Some(entry) = &self.login_entry {
                                app.offer_startup(entry.clone());
                            }
                            if let Some(source) = &self.import {
                                app.offer_import(source.clone());
                            }
                            if std::mem::take(&mut self.at_login) {
                                app.show_login_profile();
                            }
                            if let Some(cache) = &self.cache {
                                app.keep_pictures(Thumbnails::new(cache.join("thumbnails")));
                                app.files.store = Some(Downloads::new(cache.join("files")));
                            }
                            Screen::Conversations(Box::new(app))
                        }
                        Err(error) => self.log_in_because(Some(error.to_string())),
                    }
                }
                Outcome::LoggedOut {
                    reason,
                    own_backend,
                } => {
                    self.form.own_backend = own_backend;
                    self.log_in_because(reason)
                }
            };
        }
        if let Screen::Conversations(app) = &mut self.screen {
            app.receive_events();
            if app.is_signed_out() {
                app.drop_kept_data();
                self.screen = Screen::Waiting("Closing your session…");
                self.call(|accounts| {
                    let ended = "Your session ended. Log in again.";
                    let reason = match accounts.forget() {
                        Ok(()) => ended.into(),
                        Err(error) => format!("{ended} {error}"),
                    };
                    logged_out(accounts, Some(reason))
                });
            }
        }
    }

    fn log_in_because(&mut self, reason: Option<String>) -> Screen {
        self.form.notice = reason;
        self.form.appear();
        // With no session, nothing of its conversations is kept.
        if let Some(cache) = &self.cache {
            let _ = Thumbnails::new(cache.join("thumbnails")).clear();
            let _ = Downloads::new(cache.join("files")).clear();
        }
        Screen::LogIn
    }

    /// Keeps the tray's count and does what was asked there.
    fn tend_tray(&mut self) {
        let unread = match &self.screen {
            Screen::Conversations(app) => app.unread_chats(),
            _ => 0,
        };
        let Some(tray) = &mut self.tray else {
            return;
        };
        if std::mem::replace(&mut self.badge, unread) != unread {
            tray.show_unread(unread);
        }
        for asked in tray.asked() {
            match asked {
                Asked::Show => crate::instance::show(&self.ctx),
                Asked::Quit => self.ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        let colors = theme::colors(ui.visuals());
        let content = CentralPanel::default().frame(
            Frame::new()
                .fill(colors.content)
                .inner_margin(Margin::same(16)),
        );
        match &mut self.screen {
            Screen::Waiting(what) => {
                content.show(ui, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(*what).color(colors.muted_text));
                    });
                });
            }
            Screen::LogIn => {
                let asked = content.show(ui, |ui| self.form.show(ui)).inner;
                if let Some(asked) = asked {
                    self.call(move |accounts| {
                        let opened = match asked {
                            LoginAsked::LogIn(credentials) => accounts.log_in(&credentials),
                            LoginAsked::OwnBackend => accounts.connect_own(),
                        };
                        match opened {
                            Ok(account) => Outcome::Opened(account),
                            Err(error) => logged_out(accounts, Some(error)),
                        }
                    });
                }
            }
            Screen::Conversations(app) => {
                app.show(ui);
                let restart = app.take_restart_request();
                if app.wants_to_log_out() {
                    app.drop_kept_data();
                    self.screen = Screen::Waiting("Logging out…");
                    self.call(|accounts| {
                        let failed = accounts.log_out().err();
                        logged_out(accounts, failed)
                    });
                } else if app.wants_to_migrate() {
                    app.drop_kept_data();
                    self.moving = true;
                    self.screen =
                        Screen::Waiting("Moving from TuiMessenger. Keep UniChat open until done…");
                    self.call(|accounts| match accounts.migrate() {
                        Ok(account) => Outcome::Opened(account),
                        Err(reason) => reopened(accounts, reason),
                    });
                } else if let Some(done) = restart {
                    self.restart_backend(done);
                }
            }
        }
        // At once, when Settings has just changed it.
        self.apply_theme();
    }
}

impl eframe::App for Shell {
    fn logic(&mut self, _ctx: &Context, _frame: &mut eframe::Frame) {
        self.receive();
        self.tend_tray();
        // Also when the desktop changes its mind.
        self.apply_theme();
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests;
