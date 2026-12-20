use super::validate_key;
use crate::server::ServerState;
use plain_graphql::{Context, Json, Object, Result};
use plain_libs::serde_json::Value;

#[derive(Default)]
pub struct KeyValueMutation;

#[Object]
impl KeyValueMutation {
    /// Save JSON application data and return whether the stored value changed.
    fn set_key_value(&self, ctx: &Context<'_>, key: String, value: Json<Value>) -> Result<bool> {
        validate_key(&key)?;
        let state = ctx.data::<ServerState>()?;
        Ok(state.store.get()?.set_json(&key, value.0)?)
    }
}
