//! What the interface and the service say to each other.
//!
//! Frames are a four byte big endian length followed by JSON. The first frame from a client must
//! be `hello` with the token from `service.json`, anything else closes the connection.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const PROTOCOL: u32 = 1;
/// Largest frame the service accepts. Handshakes are far smaller, see `HELLO_LIMIT`.
pub const MAX_REQUEST: usize = 16 * 1024 * 1024;
pub const MAX_RESPONSE: usize = 64 * 1024 * 1024;
pub const HELLO_LIMIT: usize = 16 * 1024;

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum ToService {
    Hello {
        token: String,
        protocol: u32,
        client: String,
    },
    Call {
        id: u64,
        method: String,
        #[serde(default)]
        args: Value,
    },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum FromService {
    Welcome {
        protocol: u32,
        pid: u32,
        version: String,
        /// Empty from releases and from services older than this field.
        #[serde(default)]
        build: String,
    },
    Refused {
        reason: String,
    },
    Reply {
        id: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ok: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        err: Option<String>,
    },
    Event {
        name: String,
        payload: Value,
    },
}

pub async fn write_frame<W, T>(writer: &mut W, message: &T, limit: usize) -> io::Result<()>
where
    W: AsyncWrite + Unpin,
    T: Serialize,
{
    let body = serde_json::to_vec(message).map_err(io::Error::other)?;
    if body.len() > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "frame too large",
        ));
    }
    writer.write_all(&(body.len() as u32).to_be_bytes()).await?;
    writer.write_all(&body).await?;
    writer.flush().await
}

/// Reads one frame, or `None` when the peer closed the connection between frames.
pub async fn read_frame<R, T>(reader: &mut R, limit: usize) -> io::Result<Option<T>>
where
    R: AsyncRead + Unpin,
    T: DeserializeOwned,
{
    let mut head = [0u8; 4];
    match reader.read_exact(&mut head).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_be_bytes(head) as usize;
    if len > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "frame too large",
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Compares secrets without stopping at the first difference.
pub fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn frames_round_trip_and_end_cleanly() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        let call = ToService::Call {
            id: 7,
            method: "snapshot".into(),
            args: serde_json::json!({ "id": "x" }),
        };
        write_frame(&mut a, &call, MAX_REQUEST).await.unwrap();
        drop(a);
        match read_frame::<_, ToService>(&mut b, MAX_REQUEST)
            .await
            .unwrap()
        {
            Some(ToService::Call { id, method, args }) => {
                assert_eq!((id, method.as_str()), (7, "snapshot"));
                assert_eq!(args["id"], "x");
            }
            other => panic!("unexpected {other:?}"),
        }
        assert!(read_frame::<_, ToService>(&mut b, MAX_REQUEST)
            .await
            .unwrap()
            .is_none());
    }

    #[tokio::test]
    async fn oversized_frames_are_refused_before_allocating() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&u32::MAX.to_be_bytes()).await.unwrap();
        let err = read_frame::<_, ToService>(&mut b, HELLO_LIMIT)
            .await
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[tokio::test]
    async fn garbage_is_an_error_not_a_panic() {
        let (mut a, mut b) = tokio::io::duplex(64);
        a.write_all(&5u32.to_be_bytes()).await.unwrap();
        a.write_all(b"GET /").await.unwrap();
        assert!(read_frame::<_, ToService>(&mut b, HELLO_LIMIT)
            .await
            .is_err());
    }

    #[test]
    fn secrets_compare_by_value_and_length() {
        assert!(same_secret("abc", "abc"));
        assert!(!same_secret("abc", "abd"));
        assert!(!same_secret("abc", "abcd"));
        assert!(!same_secret("", "a"));
    }
}
