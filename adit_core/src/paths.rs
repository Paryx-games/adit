//! Where Adit keeps its data. The interface and the service must agree on this.

use crate::util::R;
use std::path::PathBuf;

pub const IDENTIFIER: &str = "dev.adit.panel";

/// Release builds keep their data apart from development builds, so trying out a change never
/// touches the servers of the installed app.
const FOLDER: &str = if cfg!(debug_assertions) {
    IDENTIFIER
} else {
    "Adit"
};

/// `ADIT_DATA_DIR` wins so test runs stay away from real servers.
pub fn data_dir() -> R<PathBuf> {
    if let Some(dir) = std::env::var_os("ADIT_DATA_DIR") {
        return Ok(PathBuf::from(dir));
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };
    base.map(|b| b.join(FOLDER))
        .ok_or_else(|| "Could not find the application data folder".to_string())
}

/// Whether tests or a custom data folder are in use, which disables machine wide side effects.
pub fn is_sandboxed() -> bool {
    std::env::var_os("ADIT_DATA_DIR").is_some()
}
