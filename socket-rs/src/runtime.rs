use std::{collections::HashMap, sync::{Arc, Mutex}};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::{sync::mpsc, task::JoinHandle};

use socket_core::{Error, Result};
use crate::{Client, Connection, Message, Server, TypedMessage};

type Handler = Arc<dyn Fn(Value) + Send + Sync>;
type Handlers = Arc<Mutex<HashMap<&'static str, Vec<Handler>>>>;
type Sender = mpsc::UnboundedSender<Message>;
type Peers = Arc<Mutex<Vec<Sender>>>;

#[derive(Serialize, Deserialize)]
struct Envelope {
    id: String,
    data: Value,
}

fn encode<T: TypedMessage>(message: T) -> Result<Message> {
    let envelope = Envelope {
        id: T::ID.to_owned(),
        data: serde_json::to_value(message)?,
    };
    Ok(Message::Text(serde_json::to_string(&envelope)?))
}

fn register<T: TypedMessage>(handlers: &Handlers, callback: impl Fn(T) + Send + Sync + 'static) {
    let handler: Handler = Arc::new(move |data| {
        if let Ok(message) = serde_json::from_value::<T>(data) {
            callback(message);
        }
    });
    handlers.lock().unwrap().entry(T::ID).or_default().push(handler);
}

fn dispatch(handlers: &Handlers, text: &str) {
    let Ok(envelope) = serde_json::from_str::<Envelope>(text) else {
        return;
    };
    let callbacks = handlers.lock().unwrap().get(envelope.id.as_str()).cloned();
    if let Some(callbacks) = callbacks {
        for callback in callbacks {
            callback(envelope.data.clone());
        }
    }
}

fn spawn_connection(connection: Connection, handlers: Handlers) -> Sender {
    let (sender, mut receiver) = mpsc::unbounded_channel();
    let control = sender.clone();
    let (mut reader, mut writer) = connection.into_parts();

    tokio::spawn(async move {
        let write = async move {
            while let Some(message) = receiver.recv().await {
                let closing = matches!(message, Message::Close(_));
                if writer.send(message).await.is_err() || closing {
                    break;
                }
            }
        };
        tokio::pin!(write);

        let read = async move {
            loop {
                match reader.recv().await {
                    Ok(Message::Text(text)) => dispatch(&handlers, &text),
                    Ok(Message::Ping(data)) => {
                        if control.send(Message::Pong(data)).is_err() {
                            return false;
                        }
                    }
                    Ok(Message::Close(data)) => {
                        return control.send(Message::Close(data)).is_ok();
                    }
                    Ok(_) => {}
                    Err(_) => return false,
                }
            }
        };

        tokio::select! {
            flush = read => {
                if flush {
                    write.await;
                }
            }
            _ = &mut write => {}
        }
    });
    sender
}

#[derive(Clone)]
pub struct SocketClient {
    sender: Sender,
    handlers: Handlers,
}

impl SocketClient {
    pub fn builder() -> SocketClientBuilder {
        SocketClientBuilder::default()
    }

    pub fn on<T: TypedMessage>(&self, callback: impl Fn(T) + Send + Sync + 'static) {
        register(&self.handlers, callback);
    }

    pub fn send<T: TypedMessage>(&self, message: T) -> Result<()> {
        self.sender.send(encode(message)?).map_err(|_| Error::Closed)
    }

    pub fn close(&self) -> Result<()> {
        self.sender.send(Message::Close(Vec::new())).map_err(|_| Error::Closed)
    }
}

#[derive(Default)]
pub struct SocketClientBuilder {
    url: Option<String>,
    handlers: Handlers,
}

impl SocketClientBuilder {
    pub fn connect(mut self, url: impl Into<String>) -> Self {
        self.url = Some(url.into());
        self
    }

    pub fn on<T: TypedMessage>(self, callback: impl Fn(T) + Send + Sync + 'static) -> Self {
        register(&self.handlers, callback);
        self
    }

    pub async fn build(self) -> Result<SocketClient> {
        let url = self.url.ok_or(Error::Handshake("missing URL"))?;
        let connection = Client::connect(&url).await?;
        let sender = spawn_connection(connection, self.handlers.clone());
        Ok(SocketClient { sender, handlers: self.handlers })
    }
}

pub struct SocketServer {
    peers: Peers,
    handlers: Handlers,
    listener: JoinHandle<()>,
}

impl SocketServer {
    pub async fn bind(address: &str) -> Result<Self> {
        let server = Server::bind(address).await?;
        let peers: Peers = Default::default();
        let handlers: Handlers = Default::default();
        let task_peers = peers.clone();
        let task_handlers = handlers.clone();

        let listener = tokio::spawn(async move {
            loop {
                let Ok((connection, _)) = server.accept().await else {
                    continue;
                };
                let sender = spawn_connection(connection, task_handlers.clone());
                let mut peers = task_peers.lock().unwrap();
                peers.retain(|peer| !peer.is_closed());
                peers.push(sender);
            }
        });
        Ok(Self { peers, handlers, listener })
    }

    pub fn on<T: TypedMessage>(&self, callback: impl Fn(T) + Send + Sync + 'static) {
        register(&self.handlers, callback);
    }

    pub fn broadcast<T: TypedMessage>(&self, message: T) -> Result<()> {
        let frame = encode(message)?;
        self.peers.lock().unwrap().retain(|peer| peer.send(frame.clone()).is_ok());
        Ok(())
    }
}

impl Drop for SocketServer {
    fn drop(&mut self) {
        self.listener.abort();
        for peer in self.peers.lock().unwrap().drain(..) {
            let _ = peer.send(Message::Close(Vec::new()));
        }
    }
}
