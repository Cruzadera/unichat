//! UniChat's desktop window.

mod accounts;
mod actions;
mod app;
mod bubble;
mod composer;
mod emoji;
mod images;
mod login;
mod notify;
mod pins;
mod profiles;
mod settings;
mod shell;
mod sidebar;
mod synthetic;
mod theme;
mod time;
mod timeline_view;
mod typing;

use std::{process::ExitCode, sync::Arc};

use accounts::{Accounts, MatrixAccounts, SyntheticAccounts};
use eframe::egui;
use unichat_store::SystemSecretStore;

const USAGE: &str = "Usage: unichat [--synthetic]

  --synthetic  show invented conversations, without a backend or an account";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let (title, accounts): (_, Arc<dyn Accounts>) = match arguments.as_slice() {
        [] => ("UniChat", Arc::new(MatrixAccounts::new(SystemSecretStore))),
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
    match run(title, accounts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("UniChat could not open its window: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(title: &str, accounts: Arc<dyn Accounts>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_app_id("unichat")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([480.0, 320.0]),
        ..Default::default()
    };
    eframe::run_native(
        "unichat",
        options,
        Box::new(|cc| {
            theme::install(&cc.egui_ctx);
            cc.egui_ctx
                .add_plugin(fastframe_emoji::EmojiPlugin::default());
            // Opens the emoji font before a frame needs it.
            std::thread::spawn(fastframe_emoji::warm_up);
            let shell = shell::Shell::new(&cc.egui_ctx, accounts, settings::Settings::path());
            Ok(Box::new(
                shell.notifying(Arc::new(notify::Desktop::default())),
            ))
        }),
    )
}
