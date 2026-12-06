#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // the same executable is both halves: `--service` runs the headless service, anything else the window
    if std::env::args().any(|a| a == "--service") {
        std::process::exit(adit_lib::run_service());
    }
    adit_lib::run()
}
