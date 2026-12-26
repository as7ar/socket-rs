use base64::{engine::general_purpose::STANDARD, Engine};
use sha1::{Digest, Sha1};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use socket_core::{Error, Result};

fn accept_key(key: &str) -> String {
    let mut sha = Sha1::new();

    sha.update(key.as_bytes());
    sha.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");

    STANDARD.encode(sha.finalize())
}

async fn headers(stream: &mut TcpStream) -> Result<String> {
    let mut bytes = Vec::new();

    while !bytes.ends_with(b"\r\n\r\n") {
        if bytes.len() >= 16384 {
            return Err(Error::Handshake("headers too large"));
        }

        bytes.push(stream.read_u8().await?);
    }

    String::from_utf8(bytes)
        .map_err(|_| Error::Handshake("invalid headers"))
}

fn header<'a>(headers: &'a str, name: &str) -> Option<&'a str> {
    headers
        .split("\r\n")
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.trim())
}

fn has_token(value: Option<&str>, token: &str) -> bool {
    value.is_some_and(|value| {
        value
            .split(',')
            .any(|part| part.trim().eq_ignore_ascii_case(token))
    })
}

pub(crate) async fn client(
    stream: &mut TcpStream,
    host: &str,
    path: &str,
) -> Result<()> {
    let key = STANDARD.encode(rand::random::<[u8; 16]>());

    let request = format!(
        "GET {path} HTTP/1.1\r\n\
         Host: {host}\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: {key}\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );

    stream.write_all(request.as_bytes()).await?;

    let response = headers(stream).await?;

    if !response.lines().next().is_some_and(|line| {
        line.starts_with("HTTP/1.1 101 ")
    })
        || !has_token(header(&response, "upgrade"), "websocket")
        || !has_token(header(&response, "connection"), "upgrade")
        || header(&response, "sec-websocket-accept")
        != Some(accept_key(&key).as_str())
        || header(&response, "sec-websocket-extensions").is_some()
        || header(&response, "sec-websocket-protocol").is_some()
    {
        return Err(Error::Handshake("invalid upgrade response"));
    }

    Ok(())
}

pub(crate) async fn server(stream: &mut TcpStream) -> Result<()> {
    let request = headers(stream).await?;
    let first = request.lines().next().unwrap_or("");
    let parts: Vec<_> = first.split_whitespace().collect();

    if parts.len() != 3
        || parts[0] != "GET"
        || parts[2] != "HTTP/1.1"
        || header(&request, "host").is_none()
        || !has_token(header(&request, "upgrade"), "websocket")
        || !has_token(header(&request, "connection"), "upgrade")
        || header(&request, "sec-websocket-version") != Some("13")
    {
        return Err(Error::Handshake("invalid upgrade request"));
    }

    let key = header(&request, "sec-websocket-key")
        .ok_or(Error::Handshake("missing key"))?;

    if !STANDARD.decode(key).is_ok_and(|value| value.len() == 16) {
        return Err(Error::Handshake("invalid key"));
    }

    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(key)
    );

    stream.write_all(response.as_bytes()).await?;

    Ok(())
}
