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
    // a name of its own, so two writers of the same file never share a temporary one
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.adit-tmp", random_secret(8)));
    let tmp = PathBuf::from(tmp);
    let result = (|| -> R<()> {
        let mut file = std::fs::File::create_new(&tmp).ctx("Could not write file")?;
        std::io::Write::write_all(&mut file, data).ctx("Could not write file")?;
        // flushed before the rename, or a power cut can leave the new name pointing at nothing
        file.sync_all().ctx("Could not write file")?;
        drop(file);
        std::fs::rename(&tmp, path).ctx("Could not replace file")
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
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

/// Names such as `NUL` or `com1.txt` open a device on Windows instead of a file.
fn reserved_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let upper = stem.to_ascii_uppercase();
    match upper.as_str() {
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" => true,
        _ => {
            let tail = upper
                .strip_prefix("COM")
                .or_else(|| upper.strip_prefix("LPT"));
            tail.is_some_and(|t| {
                matches!(
                    t,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        }
    }
}

pub fn valid_file_name(name: &str) -> R<()> {
    let bad = name.trim().is_empty()
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
        || reserved_device(name);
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
        for device in ["NUL", "con", "aux.txt", "Com1", "lpt9.log", "COM²"] {
            assert!(valid_file_name(device).is_err(), "{device}");
        }
        for fine in [
            "console.txt",
            "com10",
            "nullable",
            "lpt",
            "auxiliary.yml",
            "éé",
            "cé1",
        ] {
            assert!(valid_file_name(fine).is_ok(), "{fine}");
        }
    }

    #[test]
    fn atomic_writes_replace_the_file_and_leave_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("panel.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn atomic_writes_of_one_file_at_once_do_not_collide() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::sync::Arc::new(dir.path().join("server.properties"));
        let writers: Vec<_> = (0..8)
            .map(|n| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for _ in 0..20 {
                        write_atomic(&path, format!("writer={n}").as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        assert!(std::fs::read_to_string(&*path)
            .unwrap()
            .starts_with("writer="));
    }
}
