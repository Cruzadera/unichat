//! UniChat's desktop window.

mod accounts;
mod actions;
mod app;
mod appearance;
mod attach;
mod audio;
mod bubble;
mod composer;
mod connect;
mod emoji;
mod empty;
mod files;
mod header;
mod icons;
mod images;
mod import;
mod instance;
mod link_card;
mod location_card;
mod login;
mod logout;
mod mention_list;
mod migrate;
mod notify;
mod own_backend;
mod pins;
mod preview;
mod profiles;
mod save;
mod search;
mod settings;
mod shell;
mod sidebar;
mod startup;
mod synthetic;
mod systemd;
mod theme;
mod time;
mod timeline_view;
mod tray;
mod typing;
mod video;

use std::{path::PathBuf, process::ExitCode, sync::Arc};

use accounts::{Accounts, MatrixAccounts, SyntheticAccounts};
use eframe::egui;
use fastframe_instance::Slot;
use unichat_store::SystemSecretStore;

const USAGE: &str = "Usage: unichat [--synthetic | --autostart]

  --synthetic  show invented conversations, without a backend or an account
  --autostart  as started at login: show the profile chosen for it";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let at_login = matches!(arguments.as_slice(), [only] if only == startup::ARGUMENT);
    let real = arguments.is_empty() || at_login;
    let (title, accounts): (_, Arc<dyn Accounts>) = match arguments.as_slice() {
        _ if real => {
            let accounts = MatrixAccounts::new(SystemSecretStore);
            let mut accounts = accounts.managing(own_backend::OwnBackend::system());
            if let Some(migration) = migrate::Migration::system() {
                accounts = accounts.moving_from(migration);
            }
            ("UniChat", Arc::new(accounts))
        }
        [only] if only == "--synthetic" => {
            ("UniChat (synthetic data)", Arc::new(SyntheticAccounts))
        }
        [only] if only == "--help" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    // Invented attachments are not worth keeping.
    let cache = if real { cache_directory() } else { None };
    let slot = Slot::new(instance::APP_ID);
    // Invented conversations may be looked at beside the real ones.
    let slot = if real { slot } else { slot.scoped("synthetic") };
    let window = instance::Window::default();
    let _guard = match instance::claim(&slot, window.clone()) {
        instance::Launch::Open(guard) => guard,
        instance::Launch::Leave => return ExitCode::SUCCESS,
    };
    let start = real.then(|| Arc::new(startup::Desktop::new()) as Arc<dyn startup::LoginEntry>);
    // Invented conversations never read the owner's files.
    let import = real.then(import::source).flatten();
    match run(title, accounts, cache, window, (start, at_login), import) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("UniChat could not open its window: {error}");
            ExitCode::FAILURE
        }
    }
}

/// `$XDG_CACHE_HOME/unichat`, or the same under `~/.cache`.
fn cache_directory() -> Option<PathBuf> {
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))
        .filter(|path| path.is_absolute())?;
    Some(cache.join("unichat"))
}

fn run(
    title: &str,
    accounts: Arc<dyn Accounts>,
    cache: Option<PathBuf>,
    window: instance::Window,
    startup: (Option<Arc<dyn startup::LoginEntry>>, bool),
    import: Option<PathBuf>,
) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id(instance::APP_ID)
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "unichat",
        options,
        Box::new(move |cc| {
            // Set once: there is one window.
            let _ = window.set(cc.egui_ctx.clone());
            theme::install(&cc.egui_ctx);
            cc.egui_ctx
                .add_plugin(fastframe_emoji::EmojiPlugin::default());
            // Opens the emoji font before a frame needs it.
            std::thread::spawn(fastframe_emoji::warm_up);
            let shell = shell::Shell::new(&cc.egui_ctx, accounts, settings::Settings::path());
            Ok(Box::new(
                shell
                    .notifying(Arc::new(notify::Desktop::new(&cc.egui_ctx)))
                    .with_tray(Some(tray::Desktop::spawn(&cc.egui_ctx)))
                    .caching_in(cache)
                    .starting_with(startup.0, startup.1)
                    .importing_from(import)
                    .following(appearance::DesktopTheme::watch(&cc.egui_ctx)),
            ))
        }),
    )
}
