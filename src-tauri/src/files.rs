//! The file browser, confined to a server folder.

use crate::util::{safe_join, valid_file_name, write_atomic, Ctx, R};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const EDIT_LIMIT: u64 = 2 * 1024 * 1024;

#[derive(Serialize)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    pub modified: i64,
}

#[derive(Serialize)]
pub struct Text {
    pub content: String,
    pub modified: i64,
}

fn modified(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as i64)
}

pub fn list(root: &Path, rel: &str) -> R<Vec<Entry>> {
    let dir = safe_join(root, rel)?;
    let mut out: Vec<Entry> = std::fs::read_dir(dir)
        .ctx("Could not open the folder")?
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some(Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                dir: meta.is_dir(),
                size: meta.len(),
                modified: modified(&meta),
            })
        })
        .collect();
    out.sort_by_key(|e| (!e.dir, e.name.to_lowercase()));
    Ok(out)
}

pub fn read(root: &Path, rel: &str) -> R<Text> {
    let path = safe_join(root, rel)?;
    let meta = std::fs::metadata(&path).ctx("Could not open the file")?;
    if !meta.is_file() {
        return Err("That is not a file".into());
    }
    if meta.len() > EDIT_LIMIT {
        return Err("The file is too large to edit here".into());
    }
    let bytes = std::fs::read(&path).ctx("Could not read the file")?;
    if bytes.contains(&0) {
        return Err("This is a binary file".into());
    }
    let content = String::from_utf8(bytes).map_err(|_| "This is not a UTF-8 text file")?;
    Ok(Text {
        content,
        modified: modified(&meta),
    })
}

/// Saves a file. `expected` guards against overwriting a change made since it was opened.
pub fn write(root: &Path, rel: &str, content: &str, expected: Option<i64>) -> R<i64> {
    let path = safe_join(root, rel)?;
    if path == root {
        return Err("Pick a file".into());
    }
    if let (Some(want), Ok(meta)) = (expected, std::fs::metadata(&path)) {
        if modified(&meta) != want {
            return Err("The file changed on disk since you opened it".into());
        }
    }
    write_atomic(&path, content.as_bytes())?;
    std::fs::metadata(&path)
        .map(|m| modified(&m))
        .ctx("Could not read the file")
}

fn child(root: &Path, rel: &str, name: &str) -> R<PathBuf> {
    valid_file_name(name)?;
    let path = safe_join(root, rel)?.join(name);
    if path.exists() {
        return Err(format!("{name} already exists"));
    }
    Ok(path)
}

pub fn create(root: &Path, rel: &str, name: &str, folder: bool) -> R<()> {
    let path = child(root, rel, name)?;
    if folder {
        std::fs::create_dir(path).ctx("Could not create the folder")
    } else {
        std::fs::File::create_new(path)
            .map(|_| ())
            .ctx("Could not create the file")
    }
}

fn existing(root: &Path, rel: &str) -> R<PathBuf> {
    let path = safe_join(root, rel)?;
    if path == root {
        return Err("The server folder itself cannot be changed".into());
    }
    if !path.exists() {
        return Err("That item no longer exists".into());
    }
    Ok(path)
}

pub fn rename(root: &Path, rel: &str, name: &str) -> R<()> {
    let from = existing(root, rel)?;
    valid_file_name(name)?;
    let to = from.with_file_name(name);
    let same_ignoring_case = from
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name));
    if to.exists() && !same_ignoring_case {
        return Err(format!("{name} already exists"));
    }
    std::fs::rename(from, to).ctx("Could not rename")
}

pub fn delete(root: &Path, rels: &[String]) -> R<()> {
    let paths: Vec<PathBuf> = rels.iter().map(|r| existing(root, r)).collect::<R<_>>()?;
    trash::delete_all(paths).ctx("Could not move to the Recycle Bin")
}

fn free_name(dir: &Path, name: &str) -> PathBuf {
    let mut target = dir.join(name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    let mut n = 1;
    while target.exists() {
        target = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    target
}

/// Copies files and folders from anywhere on disk into the server folder without overwriting.
pub fn import(root: &Path, rel: &str, sources: &[String]) -> R<u32> {
    let dir = safe_join(root, rel)?;
    if !dir.is_dir() {
        return Err("Pick a folder to copy into".into());
    }
    let real_dir = dir.canonicalize().ctx("Could not resolve folder")?;
    let mut count = 0;
    for source in sources {
        let source = Path::new(source);
        let name = source
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Unsupported file name")?;
        let real = source.canonicalize().ctx("Could not read the source")?;
        if real.is_dir() && real_dir.starts_with(&real) {
            return Err("A folder cannot be copied into itself".into());
        }
        let target = free_name(&dir, name);
        for entry in walkdir::WalkDir::new(source) {
            let entry = entry.ctx("Could not read the source")?;
            let to = target.join(entry.path().strip_prefix(source).ctx("Bad path")?);
            // joining an empty relative path would add a trailing separator to a single file
            let to = if entry.depth() == 0 {
                target.clone()
            } else {
                to
            };
            if entry.file_type().is_dir() {
                std::fs::create_dir_all(&to).ctx("Could not copy")?;
            } else if entry.file_type().is_file() {
                std::fs::copy(entry.path(), &to).ctx("Could not copy")?;
                count += 1;
            }
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edit_cycle() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        create(root, "", "config", true).unwrap();
        create(root, "config", "a.yml", false).unwrap();
        assert!(create(root, "config", "a.yml", false).is_err());
        let t = read(root, "config/a.yml").unwrap();
        write(root, "config/a.yml", "x: 1", Some(t.modified)).unwrap();
        assert!(write(root, "config/a.yml", "x: 2", Some(1)).is_err());
        rename(root, "config/a.yml", "b.yml").unwrap();
        assert_eq!(read(root, "config/b.yml").unwrap().content, "x: 1");
        assert!(rename(root, "", "x").is_err());
        assert_eq!(list(root, "").unwrap()[0].name, "config");
    }

    #[test]
    fn import_never_overwrites() {
        let src = tempfile::tempdir().unwrap();
        let d = tempfile::tempdir().unwrap();
        let f = src.path().join("note.txt");
        std::fs::write(&f, "new").unwrap();
        std::fs::write(d.path().join("note.txt"), "old").unwrap();
        let sources = vec![
            f.to_string_lossy().into_owned(),
            src.path().to_string_lossy().into_owned(),
        ];
        assert_eq!(import(d.path(), "", &sources).unwrap(), 2);
        assert_eq!(
            std::fs::read_to_string(d.path().join("note.txt")).unwrap(),
            "old"
        );
        assert_eq!(
            std::fs::read_to_string(d.path().join("note (1).txt")).unwrap(),
            "new"
        );
    }

    #[test]
    fn binary_files_are_refused() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("r.mca"), [0u8, 1, 2]).unwrap();
        assert!(read(d.path(), "r.mca").is_err());
    }
}
