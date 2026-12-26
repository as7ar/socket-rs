pub trait TypedMessage: serde::Serialize + serde::de::DeserializeOwned + Send + Sync + 'static {
    const ID: &'static str;
}
