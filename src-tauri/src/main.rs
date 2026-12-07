#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // the same executable is both halves: `--service` runs the headless service, anything else the window
    if std::env::args().any(|a| a == "--service") {
        std::process::exit(adit_lib::run_service());
    }
    // `--tray` is how signing in starts Adit: no window until someone asks for one
    adit_lib::run(std::env::args().any(|a| a == "--tray"))
}
