// SPDX-License-Identifier: Apache-2.0
//! As much of WebSocket as a player of the arena needs.

use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

/// The pause between the two parts of a request.
const PAUSE: Duration = Duration::from_millis(20);

pub enum Said {
    Text(String),
    Bytes(Vec<u8>),
}

/// How a request is sent.
#[derive(Clone, Copy)]
pub enum Way {
    AtOnce,
    /// In two packets. The first ends before the name of the room.
    InPieces,
}

/// Opens a WebSocket. The key is the one of the standard's own example: nothing here depends on it being secret.
pub async fn open(address: &str, path: &str, way: Way) -> Result<(BufReader<OwnedReadHalf>, OwnedWriteHalf)> {
    let stream = TcpStream::connect(address).await.context("connecting")?;
    stream.set_nodelay(true)?;
    let (read, mut write) = stream.into_split();
    let ask = format!(
        "GET {path} HTTP/1.1\r\nHost: {address}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    let first = match way {
        Way::AtOnce => 0,
        Way::InPieces => "GET /ro".len(),
    };
    if first > 0 {
        write.write_all(&ask.as_bytes()[..first]).await?;
        tokio::time::sleep(PAUSE).await;
    }
    write.write_all(&ask.as_bytes()[first..]).await?;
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

/// The next message from the server. The server does not mask its frames, and the arena never splits a message.
pub async fn next(read: &mut BufReader<OwnedReadHalf>) -> Result<Said> {
    loop {
        let [first, second] = [read.read_u8().await?, read.read_u8().await?];
        ensure!(first & 0x80 != 0 && second < 127, "a frame the arena does not send: {first:#x} {second}");
        let length = if second < 126 { second.into() } else { read.read_u16().await? };
        let mut payload = vec![0; length.into()];
        read.read_exact(&mut payload).await?;
        match first & 15 {
            1 => return Ok(Said::Text(String::from_utf8(payload)?)),
            2 => return Ok(Said::Bytes(payload)),
            8 => bail!("the server said goodbye"),
            _ => {}
        }
    }
}

/// Sends a few bytes. A client has to mask what it sends. The mask here changes nothing.
pub async fn say(write: &mut OwnedWriteHalf, bytes: &[u8]) -> Result<()> {
    let head = [0x82, 0x80 | bytes.len() as u8, 0, 0, 0, 0];
    Ok(write.write_all(&[&head, bytes].concat()).await?)
}
