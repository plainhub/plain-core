use plain_graphql::Context;

use plain_graphql::Json;

use super::{is_local, prefs};
use plain_graphql::Object;
use plain_libs::serde_json::Value;
use plain_rs::features::prefs::pref_keys::{
    self, APP_HOME_FEATURES, AUDIO_PLAYLIST_SORT_BY, HTTP_SERVER_ENABLED,
};

#[derive(Default)]
pub struct PrefsQuery;

#[Object]
impl PrefsQuery {
    async fn prefs(
        &self,
        ctx: &Context<'_>,
        keys: Option<Vec<String>>,
    ) -> plain_graphql::Result<Json<Value>> {
        let prefs = prefs(ctx);
        let Some(keys) = keys else {
            super::super::common::require_developer_mode(ctx)?;
            return Ok(Json(Value::Object(
                prefs
                    .entries()
                    .into_iter()
                    .filter(|(key, _)| !super::local_only_in_developer_mode(key) || is_local(ctx))
                    .map(|(key, value)| {
                        let value = match key.as_str() {
                            pref_keys::PASSWORD
                            | pref_keys::DEV_TOKEN
                            | pref_keys::ADB_TOKEN
                            | pref_keys::MASTER_SECRET
                            | pref_keys::SIGNATURE_PRIVATE_KEY
                            | pref_keys::ENCRYPTION_PRIVATE_KEY
                            | pref_keys::OPAQUE_SERVER_SETUP
                            | pref_keys::OPAQUE_PASSWORD_RECORD => Value::String("*****".into()),
                            _ => value,
                        };
                        (key, value)
                    })
                    .collect(),
            )));
        };
        let mut values = plain_libs::serde_json::Map::new();
        for key in keys {
            if !pref_keys::readable(&key, is_local(ctx)) {
                return Err(plain_graphql::Error::new("Preference is not accessible"));
            }
            let value = prefs.get::<Value>(&key)?;
            if value.is_some() || matches!(key.as_str(), APP_HOME_FEATURES | AUDIO_PLAYLIST_SORT_BY | HTTP_SERVER_ENABLED) {
                if let Some(value) =
                    plain_rs::features::prefs::settings::get_entry(prefs, &key)?.or(value)
                {
                    values.insert(key, value);
                }
            }
        }
        Ok(Json(Value::Object(values)))
    }
}
