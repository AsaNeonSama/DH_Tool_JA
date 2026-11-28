#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

/// Entry point that starts the `DH_ServerLauncher_JA` desktop application.
fn main() -> ExitCode {
    if let Err(err) = dh_server_launcher::gui::run_tauri_app() {
        eprintln!("{err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
