//! Starting the service when you sign in to Windows, without administrator rights.

use crate::util::R;
use std::path::Path;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::util::Ctx;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
    use winreg::RegKey;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Adit";

    pub fn set(enabled: bool, exe: &Path) -> R<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let (key, _) = hkcu
            .create_subkey_with_flags(RUN, KEY_WRITE)
            .ctx("Could not open the startup list")?;
        if enabled {
            let command = format!("\"{}\" --service", exe.display());
            key.set_value(NAME, &command)
                .ctx("Could not add Adit to startup")
        } else {
            match key.delete_value(NAME) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("Could not remove Adit from startup: {e}")),
            }
        }
    }

    pub fn is_enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(RUN, KEY_READ)
            .and_then(|k| k.get_value::<String, _>(NAME))
            .is_ok()
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn set(enabled: bool, _: &Path) -> R<()> {
        if enabled {
            Err("Starting at sign in is only available on Windows".into())
        } else {
            Ok(())
        }
    }

    pub fn is_enabled() -> bool {
        false
    }
}

/// Adds or removes the startup entry. Test runs with their own data folder never touch the registry.
pub fn set(enabled: bool, exe: &Path) -> R<()> {
    if crate::paths::is_sandboxed() {
        return Ok(());
    }
    imp::set(enabled, exe)
}

pub fn is_enabled() -> bool {
    imp::is_enabled()
}
