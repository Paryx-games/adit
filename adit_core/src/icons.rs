//! Custom server icons: a picture you chose, or the one the Minecraft server itself uses.

use crate::core::Core;
use crate::util::{Ctx, R};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::path::PathBuf;

const LIMIT: usize = 4 * 1024 * 1024;

fn dir(core: &Core) -> PathBuf {
    core.root.join("icons")
}

/// Gives a duplicated server the same custom picture.
pub fn copy(core: &Core, from: &str, to: &str) {
    for ext in ["png", "gif"] {
        let source = dir(core).join(format!("{from}.{ext}"));
        if source.is_file() {
            let _ = std::fs::copy(source, dir(core).join(format!("{to}.{ext}")));
        }
    }
}

fn is_gif(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF8")
}

fn decode(data: &str) -> R<Vec<u8>> {
    // a data URL is accepted as well as bare base64
    let data = data.split_once(',').map_or(data, |(_, rest)| rest);
    let bytes = STANDARD
        .decode(data.trim())
        .ctx("That picture could not be read")?;
    if bytes.is_empty() || bytes.len() > LIMIT {
        return Err("Pick a picture under 4 MB".into());
    }
    Ok(bytes)
}

/// A centred square crop of `bytes`, scaled to `side` pixels, as PNG. A GIF gives its first frame.
fn square_png(bytes: &[u8], side: u32) -> R<Vec<u8>> {
    let img = image::load_from_memory(bytes)
        .map_err(|_| "That picture format is not supported".to_string())?;
    let (w, h) = (img.width(), img.height());
    let edge = w.min(h);
    let square = img.crop_imm((w - edge) / 2, (h - edge) / 2, edge, edge);
    let small = square.resize_exact(side, side, image::imageops::FilterType::Lanczos3);
    let mut out = std::io::Cursor::new(Vec::new());
    small
        .write_to(&mut out, image::ImageFormat::Png)
        .ctx("Could not convert the picture")?;
    Ok(out.into_inner())
}

/// Turns any picture the `image` crate understands into a 128 pixel square PNG.
pub fn convert(data: &str) -> R<String> {
    Ok(STANDARD.encode(square_png(&decode(data)?, 128)?))
}

fn file_for(core: &Core, id: &str) -> Option<PathBuf> {
    ["png", "gif"]
        .iter()
        .map(|ext| dir(core).join(format!("{id}.{ext}")))
        .find(|p| p.is_file())
}

/// Keeps a picture for a server and points the server at it. A GIF stays as it is so it can move.
pub fn set_file(core: &Core, id: &str, data: &str) -> R<()> {
    let server = core.server(id)?;
    let bytes = decode(data)?;
    let ext = if is_gif(&bytes) {
        "gif"
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "png"
    } else {
        return Err("Convert the picture to PNG first".into());
    };
    std::fs::create_dir_all(dir(core)).ctx("Could not save the icon")?;
    for old in ["png", "gif"] {
        let _ = std::fs::remove_file(dir(core).join(format!("{}.{old}", server.id)));
    }
    std::fs::write(dir(core).join(format!("{}.{ext}", server.id)), &bytes)
        .ctx("Could not save the icon")?;
    // Minecraft shows `server-icon.png` (64 by 64) in the multiplayer list, so players see it too.
    // It is read when the server starts.
    if !server.external() {
        std::fs::write(server.dir.join("server-icon.png"), square_png(&bytes, 64)?)
            .ctx("Could not save server-icon.png in the server folder")?;
    }
    core.edit_server(id, |s| s.icon = "file".into())?;
    Ok(())
}

/// The picture to show for a server whose icon is `file` or `server`, as a data URL.
pub fn read(core: &Core, id: &str) -> R<Option<String>> {
    let server = core.server(id)?;
    let (bytes, mime) = match server.icon.as_str() {
        "file" => match file_for(core, id) {
            Some(path) => {
                let bytes = std::fs::read(&path).ctx("Could not read the icon")?;
                let mime = if is_gif(&bytes) {
                    "image/gif"
                } else {
                    "image/png"
                };
                (bytes, mime)
            }
            None => return Ok(None),
        },
        "server" => match std::fs::read(server.dir.join("server-icon.png")) {
            Ok(bytes) if bytes.len() <= LIMIT => (bytes, "image/png"),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    Ok(Some(format!(
        "data:{mime};base64,{}",
        STANDARD.encode(bytes)
    )))
}

/// The server's own `server-icon.png` for a folder that is about to be imported.
pub fn read_folder(path: &std::path::Path) -> Option<String> {
    let bytes = std::fs::read(path.join("server-icon.png")).ok()?;
    (bytes.len() <= LIMIT).then(|| format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_becomes_a_square_png() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(40, 20)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let out = STANDARD
            .decode(convert(&STANDARD.encode(png.into_inner())).unwrap())
            .unwrap();
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (128, 128));
        assert!(convert(&STANDARD.encode(b"not a picture")).is_err());
    }

    #[test]
    fn the_minecraft_icon_is_64_pixels_square() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(300, 100)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let out = square_png(&png.into_inner(), 64).unwrap();
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (64, 64));
    }
}
