//! HTTP helpers with checksum verification.

use crate::util::{Ctx, R};
use futures_util::StreamExt;
use sha1::Digest;
use std::io::Read;
use std::path::Path;
use tokio::io::AsyncWriteExt;

pub enum Checksum {
    None,
    Sha1(String),
    Sha256(String),
    Sha512(String),
    Md5(String),
}

enum Hasher {
    None,
    Sha1(sha1::Sha1),
    Sha256(sha2::Sha256),
    Sha512(sha2::Sha512),
    Md5(md5::Md5),
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("AditPanel/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(std::time::Duration::from_secs(15))
        .read_timeout(std::time::Duration::from_secs(60))
        .build()
        .expect("http client")
}

pub async fn json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> R<T> {
    let res = req.send().await.ctx("Network request failed")?;
    let status = res.status();
    if !status.is_success() {
        return Err(format!(
            "{} answered {status}",
            res.url().host_str().unwrap_or("Server")
        ));
    }
    res.json().await.ctx("Unexpected response")
}

/// Streams `url` into `dest`. The file only appears once it is complete and verified.
pub async fn file(
    http: &reqwest::Client,
    url: &str,
    dest: &Path,
    sum: Checksum,
    mut progress: impl FnMut(u64, Option<u64>),
) -> R<()> {
    if !url.starts_with("https://") {
        return Err("Refusing a download that is not HTTPS".into());
    }
    if let Some(p) = dest.parent() {
        tokio::fs::create_dir_all(p)
            .await
            .ctx("Could not create folder")?;
    }
    let part = dest.with_extension("adit-part");
    let result = async {
        let res = http
            .get(url)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .ctx("Download failed")?;
        let total = res.content_length();
        let mut out = tokio::fs::File::create(&part)
            .await
            .ctx("Could not create file")?;
        let (mut hasher, want) = match &sum {
            Checksum::None => (Hasher::None, String::new()),
            Checksum::Sha1(s) => (Hasher::Sha1(Default::default()), s.clone()),
            Checksum::Sha256(s) => (Hasher::Sha256(Default::default()), s.clone()),
            Checksum::Sha512(s) => (Hasher::Sha512(Default::default()), s.clone()),
            Checksum::Md5(s) => (Hasher::Md5(Default::default()), s.clone()),
        };
        let mut done = 0u64;
        let mut stream = res.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.ctx("Download interrupted")?;
            match &mut hasher {
                Hasher::None => {}
                Hasher::Sha1(h) => h.update(&chunk),
                Hasher::Sha256(h) => h.update(&chunk),
                Hasher::Sha512(h) => h.update(&chunk),
                Hasher::Md5(h) => md5::Digest::update(h, &chunk),
            }
            out.write_all(&chunk).await.ctx("Could not write file")?;
            done += chunk.len() as u64;
            progress(done, total);
        }
        out.flush().await.ctx("Could not write file")?;
        drop(out);
        let got = match hasher {
            Hasher::None => String::new(),
            Hasher::Sha1(h) => hex(&h.finalize()),
            Hasher::Sha256(h) => hex(&h.finalize()),
            Hasher::Sha512(h) => hex(&h.finalize()),
            Hasher::Md5(h) => hex(&md5::Digest::finalize(h)),
        };
        if !got.eq_ignore_ascii_case(&want) {
            return Err("Checksum mismatch, the download is corrupt".into());
        }
        tokio::fs::rename(&part, dest)
            .await
            .ctx("Could not save file")
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

/// The SHA-1 of a file as hex, with the number of bytes read.
pub fn sha1_file(path: &Path) -> std::io::Result<(String, u64)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = sha1::Sha1::new();
    let mut buffer = [0; 64 * 1024];
    let mut size = 0;
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok((hex(&hasher.finalize()), size))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_a_file_longer_than_one_read() {
        let path = std::env::temp_dir().join(format!("adit-sha1-{}", std::process::id()));
        std::fs::write(&path, vec![b'a'; 1_000_000]).unwrap();
        let (sha1, size) = sha1_file(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(sha1, "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
        assert_eq!(size, 1_000_000);
    }
}
