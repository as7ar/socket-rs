mod common;

use common::ChatMessage;
use socket_rs::SocketClient;
use tokio::sync::mpsc;

#[tokio::main(flavor = "current_thread")]
async fn main() -> socket_core::Result<()> {
    let (sender, mut receiver) = mpsc::unbounded_channel();

    let client = SocketClient::builder()
        .connect("ws://127.0.0.1:8080")
        .on::<ChatMessage>(move |message| {
            let _ = sender.send(message);
        })
        .build()
        .await?;

    client.send(ChatMessage {
        content: "Hello, World!".into(),
    })?;

    if let Some(message) = receiver.recv().await {
        println!("Received: {}", message.content);
    }

    client.close()?;
    Ok(())
}
