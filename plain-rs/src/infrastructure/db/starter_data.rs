use super::{DChat, Db, repositories::chat};
use crate::features::{enums::DataType, record_id};
use crate::infrastructure::host::startup::StarterData;
use plain_libs::anyhow::Result;
use plain_libs::rusqlite::params;
use plain_libs::serde_json::json;

const STARTER_DATA_INSERTED: &str = "starter_data_inserted";

pub(crate) fn insert_once(db: &Db, data: &StarterData) -> Result<()> {
    db.with_conn(|connection| {
        let tx = connection.transaction()?;
        let initialized: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM key_values WHERE key IN (?1,?2) AND value='true')",
            [
                crate::features::prefs::pref_keys::ONBOARDING_COMPLETED,
                STARTER_DATA_INSERTED,
            ],
            |row| row.get(0),
        )?;
        if initialized {
            return Ok(());
        }
        if let Some(samples) = &data.samples
            && samples
                .room_database_directory
                .join("plain.db")
                .try_exists()?
        {
            return Ok(());
        }
        let content = json!({
            "type": "MESSAGE",
            "value": {"text": data.welcome_message, "format": "PLAIN", "items": []}
        });
        let welcome = DChat::new("local", "me", "", &content.to_string());
        chat::insert(&tx, &welcome)?;

        if let Some(data) = &data.samples {
            let mut tags = tx.prepare(
                "INSERT INTO tags (id,name,type,created_at,updated_at) VALUES (?1,?2,?3,?4,?4)",
            )?;
            for (kind, name) in [
                (DataType::Audio, &data.light_music),
                (DataType::Video, &data.movie),
                (DataType::Image, &data.family),
                (DataType::Sms, &data.important),
                (DataType::Sms, &data.todo),
                (DataType::Contact, &data.family),
                (DataType::Contact, &data.important),
                (DataType::Note, &data.personal),
                (DataType::Note, &data.work),
            ] {
                tags.execute(params![
                    record_id::generate(),
                    name,
                    kind,
                    welcome.created_at
                ])?;
            }
            tx.execute(
            "INSERT INTO notes (id,title,content,created_at,updated_at) VALUES (?1,?2,?3,?4,?4)",
            params![
                record_id::generate(),
                note_title(&data.sample_note),
                data.sample_note,
                welcome.created_at,
            ],
        )?;
        }
        plain_libs::kv::set_in_connection(&tx, STARTER_DATA_INSERTED, Some("true"))?;
        tx.commit()?;
        Ok(())
    })
}

fn note_title(sample: &str) -> String {
    let mut utf16_length = 0;
    let end = sample
        .char_indices()
        .find_map(|(index, character)| {
            utf16_length += character.len_utf16();
            (utf16_length > 100).then_some(index)
        })
        .unwrap_or(sample.len());
    let mut title = sample[..end].replace('\n', "");
    if utf16_length >= 100 {
        title.push_str("...");
    }
    title
}
