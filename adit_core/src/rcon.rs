//! Minimal Source RCON client, used to poll the server without cluttering its log.

use crate::util::{Ctx, R};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

pub struct Rcon {
    stream: TcpStream,
    id: i32,
}

const AUTH: i32 = 3;
const COMMAND: i32 = 2;
const LIMIT: Duration = Duration::from_secs(5);

impl Rcon {
    pub async fn connect(port: u16, password: &str) -> R<Self> {
        let stream = timeout(LIMIT, TcpStream::connect(("127.0.0.1", port)))
            .await
            .ctx("RCON timed out")?
            .ctx("RCON connection failed")?;
        let mut rcon = Self { stream, id: 0 };
        rcon.request(AUTH, password).await?;
        Ok(rcon)
    }

    pub async fn command(&mut self, cmd: &str) -> R<String> {
        self.request(COMMAND, cmd).await
    }

    async fn request(&mut self, kind: i32, body: &str) -> R<String> {
        self.id += 1;
        let mut packet = Vec::with_capacity(body.len() + 14);
        packet.extend_from_slice(&((body.len() + 10) as i32).to_le_bytes());
        packet.extend_from_slice(&self.id.to_le_bytes());
        packet.extend_from_slice(&kind.to_le_bytes());
        packet.extend_from_slice(body.as_bytes());
        packet.extend_from_slice(&[0, 0]);
        timeout(LIMIT, self.stream.write_all(&packet))
            .await
            .ctx("RCON timed out")?
            .ctx("RCON write failed")?;
        let (id, mut body_bytes) = timeout(LIMIT, self.read()).await.ctx("RCON timed out")??;
        // long replies arrive as several packets, each but the last holding 4096 characters
        let mut last = body_bytes.len();
        while last >= 4096 && id == self.id && body_bytes.len() < 4_000_000 {
            let mut peek = [0u8; 1];
            match timeout(Duration::from_millis(400), self.stream.peek(&mut peek)).await {
                Ok(Ok(1..)) => {
                    let (_, more) = timeout(LIMIT, self.read()).await.ctx("RCON timed out")??;
                    last = more.len();
                    body_bytes.extend(more);
                }
                _ => break,
            }
        }
        let text = String::from_utf8_lossy(&body_bytes).into_owned();
        if id == -1 {
            return Err("RCON password rejected".into());
        }
        if id != self.id {
            return Err("RCON replies are out of sync".into());
        }
        Ok(text)
    }

    async fn read(&mut self) -> R<(i32, Vec<u8>)> {
        let len = self.stream.read_i32_le().await.ctx("RCON closed")?;
        if !(10..=65_536).contains(&len) {
            return Err("Bad RCON packet".into());
        }
        let mut buf = vec![0; len as usize];
        self.stream.read_exact(&mut buf).await.ctx("RCON closed")?;
        let id = i32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        Ok((id, buf[8..buf.len() - 2].to_vec()))
    }
}
