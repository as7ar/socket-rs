use tokio::net::TcpStream;
use socket_core::{Error, Result};
use crate::{handshake, protocol::Role, Connection};

pub struct Client;

impl Client {
    pub async fn connect(url: &str) -> Result<Connection> {
        let rest = url
            .strip_prefix("ws://")
            .ok_or(Error::Handshake("only ws:// is supported"))?;

        let (authority, path) = match rest.split_once('/') {
            Some((authority, path)) => (authority, format!("/{path}")),
            None => (rest, "/".to_owned()),
        };

        if authority.is_empty()
            || authority.contains(['\r', '\n', '#', '?', '@'])
            || path.contains(['\r', '\n', '#'])
        {
            return Err(Error::Handshake("invalid URL"));
        }

        let address = if authority.contains(':') {
            authority.to_owned()
        } else {
            format!("{authority}:80")
        };

        let mut stream = TcpStream::connect(address).await?;

        handshake::client(&mut stream, authority, &path).await?;

        Ok(Connection::new(stream, Role::Client))
    }
}
