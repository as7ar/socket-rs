mod common;

use common::ChatMessage;
use socket_rs::SocketServer;
use tokio::sync::mpsc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> socket_core::Result<()> {
    let server = SocketServer::bind("127.0.0.1:8080").await?;
    let (sender, mut receiver) = mpsc::unbounded_channel::<ChatMessage>();

    server.on::<ChatMessage>(move |message| {
        let _ = sender.send(message);
    });

    println!("Server Started: ws://127.0.0.1:8080");

    while let Some(message) = receiver.recv().await {
        println!("Received : {}", message.content);
        server.broadcast(message)?;
    }

    Ok(())
}
