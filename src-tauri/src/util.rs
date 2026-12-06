use std::path::{Path, PathBuf};
use std::process::Command;

pub type R<T> = Result<T, String>;

/// Attaches a human readable context to any error.
pub trait Ctx<T> {
    fn ctx(self, what: &str) -> R<T>;
}

impl<T, E: std::fmt::Display> Ctx<T> for Result<T, E> {
    fn ctx(self, what: &str) -> R<T> {
        self.map_err(|e| format!("{what}: {e}"))
    }
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn new_id() -> String {
    format!("{:012x}", rand::random::<u64>() & 0xffff_ffff_ffff)
}

pub fn random_secret(len: usize) -> String {
    use rand::{distributions::Alphanumeric, Rng};
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

/// Stops a console window flashing up for every child process on Windows.
pub fn no_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Writes through a temporary file so a crash never leaves a half written file.
pub fn write_atomic(path: &Path, data: &[u8]) -> R<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ctx("Could not create folder")?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".adit-tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, data).ctx("Could not write file")?;
    std::fs::rename(&tmp, path).ctx("Could not replace file")
}

/// Joins a user supplied relative path onto `root`, refusing anything that escapes it.
pub fn safe_join(root: &Path, rel: &str) -> R<PathBuf> {
    let mut out = root.to_path_buf();
    for part in rel.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return Err("Path leaves the server folder".into()),
            p if p.contains(':') || p.contains('\0') => return Err("Invalid path".into()),
            // Windows silently drops trailing dots and spaces, which can alias other names
            p if p.ends_with('.') || p.ends_with(' ') => return Err("Invalid file name".into()),
            p => out.push(p),
        }
    }
    // a symlink or junction inside the folder must not lead back out of it
    let mut probe = out.clone();
    while !probe.exists() {
        if !probe.pop() {
            break;
        }
    }
    if probe.exists() && root.exists() {
        let real = probe.canonicalize().ctx("Could not resolve path")?;
        let real_root = root.canonicalize().ctx("Could not resolve server folder")?;
        if !real.starts_with(&real_root) {
            return Err("Path leaves the server folder".into());
        }
    }
    Ok(out)
}

pub fn valid_file_name(name: &str) -> R<()> {
    let bad = name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c));
    if bad {
        Err(format!("\"{name}\" is not a valid file name"))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_join_blocks_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        assert!(safe_join(root, "../x").is_err());
        assert!(safe_join(root, "a/../../x").is_err());
        assert!(safe_join(root, "C:/Windows").is_err());
        assert!(safe_join(root, "a\\..\\..\\x").is_err());
        assert!(safe_join(root, "world./x").is_err());
        assert_eq!(
            safe_join(root, "a/b.txt").unwrap(),
            root.join("a").join("b.txt")
        );
        assert_eq!(safe_join(root, "/etc").unwrap(), root.join("etc"));
        assert_eq!(safe_join(root, "").unwrap(), root);
    }

    #[test]
    fn file_names() {
        assert!(valid_file_name("server.properties").is_ok());
        for bad in ["", "..", "a/b", "a\\b", "x.", "q?", "con:"] {
            assert!(valid_file_name(bad).is_err(), "{bad}");
        }
    }
}
