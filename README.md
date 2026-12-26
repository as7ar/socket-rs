# socket-rs

An asynchronous WebSocket library for Rust, built on Tokio, with type-safe messaging and procedural macros.

## Features

- WebSocket client and server APIs
- Typed message handlers using `#[message]`
- JSON serialization and deserialization with Serde
- Server-side broadcasting
- Text, binary, ping, pong, and close frames through the lower-level API
- Fragmented message handling

## Installation

```bash
cargo add socket-rs
```

For the async runtime, add Tokio:

```bash
cargo add tokio --features macros,rt,sync
```

The `socket-core` and `socket-macro` crates are included as dependencies and re-exported through `socket-rs`. You don't need to add them separately.

## Quick start

Define a message type shared by the client and server:

```rust
use socket_rs::message;

#[message(id = "chat")]
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub content: String,
}
```

The macro derives Serde serialization and implements `TypedMessage` using the given ID. Use the same ID and compatible fields on both ends.

### Server

```rust
use socket_rs::SocketServer;

// Import ChatMessage from your shared message module.

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = SocketServer::bind("127.0.0.1:8080").await?;

    server.on::<ChatMessage>(|message| {
        println!("Received: {}", message.content);
    });

    std::future::pending::<()>().await;
    Ok(())
}
```

To broadcast a message to connected clients, use `server.broadcast(message)?`.

### Client

```rust
use socket_rs::SocketClient;

// Import ChatMessage from your shared message module.

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = SocketClient::builder()
        .connect("ws://127.0.0.1:8080")
        .on::<ChatMessage>(|message| {
            println!("Received: {}", message.content);
        })
        .build()
        .await?;

    client.send(ChatMessage {
        content: "Hello, World!".into(),
    })?;

    client.close()?;
    Ok(())
}
```

## Message format

Typed messages are sent as JSON text frames with an ID and data payload:

```json
{
  "id": "chat",
  "data": {
    "content": "Hello, World!"
  }
}
```

## Lower-level API

Use `Client::connect` or `Server::bind` and `Server::accept` to work directly with a `Connection`. The connection provides asynchronous `send`, `recv`, and `close` methods.

## Examples

The repository includes client and server examples:

```bash
cargo run -p socket-rs --example server
cargo run -p socket-rs --example client
```

Run the server first, then start the client in another terminal.

## Workspace

| Crate | Purpose |
| --- | --- |
| `socket-rs` | WebSocket client, server, and typed messaging API |
| `socket-core` | Shared message trait and error types |
| `socket-macro` | Procedural macro for defining typed messages |

## License

Licensed under GPL-3.0-only.
