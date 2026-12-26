use socket_rs::message;

#[message(id = "chat_message")]
pub struct ChatMessage {
    pub content: String,
}
