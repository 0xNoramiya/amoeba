// SPDX-License-Identifier: Apache-2.0
//! As much of WebSocket as a player of the arena needs.

use anyhow::{Context, Result, bail, ensure};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

pub enum Said {
    Text(String),
    Bytes(Vec<u8>),
}

/// Asks for a WebSocket. The key is the one of the standard's own example: nothing here depends on it being secret.
pub async fn open(address: &str) -> Result<(BufReader<OwnedReadHalf>, OwnedWriteHalf)> {
    let stream = TcpStream::connect(address).await.context("connecting")?;
    stream.set_nodelay(true)?;
    let (read, mut write) = stream.into_split();
    let ask = format!(
        "GET / HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    write.write_all(ask.as_bytes()).await?;
    let mut read = BufReader::with_capacity(1024, read);
    let mut line = String::new();
    read.read_line(&mut line).await?;
    ensure!(line.starts_with("HTTP/1.1 101"), "no WebSocket here: {line:?}");
    while line != "\r\n" {
        line.clear();
        ensure!(read.read_line(&mut line).await? > 0, "closed in the middle of the answer");
    }
    Ok((read, write))
}

/// The next thing the server says. It has no masks, and the arena never cuts a message.
pub async fn next(read: &mut BufReader<OwnedReadHalf>) -> Result<Said> {
    loop {
        let [first, second] = [read.read_u8().await?, read.read_u8().await?];
        ensure!(first & 0x80 != 0 && second < 126, "a frame the arena does not send: {first:#x} {second}");
        let mut payload = vec![0; second.into()];
        read.read_exact(&mut payload).await?;
        match first & 15 {
            1 => return Ok(Said::Text(String::from_utf8(payload)?)),
            2 => return Ok(Said::Bytes(payload)),
            8 => bail!("the server said goodbye"),
            _ => {}
        }
    }
}

/// Says a few bytes. What a client says is masked, here with a mask that changes nothing.
pub async fn say(write: &mut OwnedWriteHalf, bytes: &[u8]) -> Result<()> {
    let head = [0x82, 0x80 | bytes.len() as u8, 0, 0, 0, 0];
    Ok(write.write_all(&[&head, bytes].concat()).await?)
}
