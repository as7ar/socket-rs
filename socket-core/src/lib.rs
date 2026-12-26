pub mod error;
pub use error::*;

pub trait TypedMessage: serde::Serialize + serde::de::DeserializeOwned + Send + Sync + 'static {
    const ID: &'static str;
}
