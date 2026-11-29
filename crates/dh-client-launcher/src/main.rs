#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

/// Entry point for `DH_TOOL_JA_ClientLauncher.exe`.
fn main() -> ExitCode {
    match dh_client_launcher::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
