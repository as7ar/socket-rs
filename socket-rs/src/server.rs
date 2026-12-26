use std::net::SocketAddr;

use tokio::net::TcpListener;

use socket_core::{Result};
use crate::{handshake, protocol::Role, Connection};

pub struct Server {
    listener: TcpListener,
}

impl Server {
    pub async fn bind(address: &str) -> Result<Self> {
        Ok(Self {
            listener: TcpListener::bind(address).await?,
        })
    }

    pub async fn accept(&self) -> Result<(Connection, SocketAddr)> {
        let (mut stream, address) = self.listener.accept().await?;

        handshake::server(&mut stream).await?;

        Ok((Connection::new(stream, Role::Server), address))
    }
}
