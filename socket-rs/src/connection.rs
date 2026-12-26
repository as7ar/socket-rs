use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, tcp::{OwnedReadHalf, OwnedWriteHalf}};

use socket_core::{Error, Result};
use crate::{protocol::{Role, MAX_MESSAGE}, Message};

pub struct Connection {
    reader: Reader,
    writer: Writer,
}

pub(crate) struct Reader {
    stream: OwnedReadHalf,
    role: Role,
    fragmented: Option<(u8, Vec<u8>)>,
}

pub(crate) struct Writer {
    stream: OwnedWriteHalf,
    role: Role,
    closing: bool,
}

impl Connection {
    pub(crate) fn new(stream: TcpStream, role: Role) -> Self {
        let (read, write) = stream.into_split();
        Self {
            reader: Reader { stream: read, role, fragmented: None },
            writer: Writer { stream: write, role, closing: false },
        }
    }

    pub(crate) fn into_parts(self) -> (Reader, Writer) {
        (self.reader, self.writer)
    }

    pub async fn send(&mut self, message: Message) -> Result<()> {
        self.writer.send(message).await
    }

    pub async fn recv(&mut self) -> Result<Message> {
        let message = self.reader.recv().await?;
        match &message {
            Message::Ping(data) if !self.writer.closing => {
                self.writer.send(Message::Pong(data.clone())).await?;
            }
            Message::Close(data) if !self.writer.closing => {
                self.writer.send(Message::Close(data.clone())).await?;
            }
            _ => {}
        }
        Ok(message)
    }

    pub async fn close(&mut self) -> Result<()> {
        self.send(Message::Close(Vec::new())).await
    }
}

impl Writer {
    pub async fn send(&mut self, message: Message) -> Result<()> {
        if self.closing {
            return Err(Error::Closed);
        }

        let (opcode, payload) = match message {
            Message::Text(text) => (1, text.into_bytes()),
            Message::Binary(data) => (2, data),
            Message::Close(data) => (8, data),
            Message::Ping(data) => (9, data),
            Message::Pong(data) => (10, data),
        };

        if payload.len() > MAX_MESSAGE {
            return Err(Error::TooLarge);
        }

        if opcode >= 8 && payload.len() > 125 {
            return Err(Error::Protocol("control payload too large"));
        }

        if opcode == 8 {
            validate_close(&payload)?;
        }

        let masked = self.role == Role::Client;
        let flag = if masked { 0x80 } else { 0 };
        let mut frame = vec![0x80 | opcode];

        match payload.len() {
            0..=125 => frame.push(flag | payload.len() as u8),

            126..=65535 => {
                frame.push(flag | 126);
                frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
            }

            _ => {
                frame.push(flag | 127);
                frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
            }
        }

        if masked {
            let key = rand::random::<[u8; 4]>();

            frame.extend_from_slice(&key);
            frame.extend(
                payload
                    .iter()
                    .enumerate()
                    .map(|(index, byte)| byte ^ key[index % 4]),
            );
        } else {
            frame.extend_from_slice(&payload);
        }

        self.stream.write_all(&frame).await?;

        if opcode == 8 {
            self.closing = true;
        }

        Ok(())
    }

}

impl Reader {
    pub async fn recv(&mut self) -> Result<Message> {
        loop {
            let mut head = [0; 2];
            self.stream.read_exact(&mut head).await?;

            let fin = head[0] & 0x80 != 0;
            let opcode = head[0] & 0x0f;
            let masked = head[1] & 0x80 != 0;

            if head[0] & 0x70 != 0
                || !matches!(opcode, 0 | 1 | 2 | 8 | 9 | 10)
            {
                return Err(Error::Protocol("invalid frame header"));
            }

            if masked != (self.role == Role::Server) {
                return Err(Error::Protocol("invalid mask"));
            }

            let length = match head[1] & 0x7f {
                126 => {
                    let length = self.stream.read_u16().await? as u64;

                    if length < 126 {
                        return Err(Error::Protocol("non-minimal length"));
                    }

                    length
                }

                127 => {
                    let length = self.stream.read_u64().await?;

                    if length < 65536 || length >> 63 != 0 {
                        return Err(Error::Protocol("invalid length"));
                    }

                    length
                }

                length => length as u64,
            };

            if opcode >= 8 && (!fin || length > 125) {
                return Err(Error::Protocol("invalid control frame"));
            }

            if length > MAX_MESSAGE as u64 {
                return Err(Error::TooLarge);
            }

            let key = if masked {
                let mut key = [0; 4];
                self.stream.read_exact(&mut key).await?;
                Some(key)
            } else {
                None
            };

            let mut data = vec![0; length as usize];
            self.stream.read_exact(&mut data).await?;

            if let Some(key) = key {
                for (index, byte) in data.iter_mut().enumerate() {
                    *byte ^= key[index % 4];
                }
            }

            match opcode {
                8 => {
                    validate_close(&data)?;

                    return Ok(Message::Close(data));
                }

                9 => {
                    return Ok(Message::Ping(data));
                }

                10 => return Ok(Message::Pong(data)),

                0 => {
                    let (_, buffer) = self
                        .fragmented
                        .as_mut()
                        .ok_or(Error::Protocol("unexpected continuation"))?;

                    if data.len() > MAX_MESSAGE - buffer.len() {
                        return Err(Error::TooLarge);
                    }

                    buffer.extend_from_slice(&data);

                    if fin {
                        let (kind, data) = self.fragmented.take().unwrap();
                        return decode(kind, data);
                    }
                }

                1 | 2 => {
                    if self.fragmented.is_some() {
                        return Err(Error::Protocol("unfinished message"));
                    }

                    if fin {
                        return decode(opcode, data);
                    }

                    self.fragmented = Some((opcode, data));
                }

                _ => unreachable!(),
            }
        }
    }

}

fn decode(opcode: u8, data: Vec<u8>) -> Result<Message> {
    match opcode {
        1 => Ok(Message::Text(String::from_utf8(data)?)),
        2 => Ok(Message::Binary(data)),
        _ => Err(Error::Protocol("invalid data opcode")),
    }
}

fn validate_close(data: &[u8]) -> Result<()> {
    if data.len() == 1 {
        return Err(Error::Protocol("invalid close payload"));
    }

    if data.len() >= 2 {
        let code = u16::from_be_bytes([data[0], data[1]]);

        if !matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999) {
            return Err(Error::Protocol("invalid close code"));
        }

        std::str::from_utf8(&data[2..])
            .map_err(|_| Error::Protocol("invalid close reason"))?;
    }

    Ok(())
}
