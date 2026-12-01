use super::{pending_revision, save_size};
use crate::features::enums::DataType;
use crate::infrastructure::host::bridge::Host;
use crate::runtime::Runtime;
use plain_libs::serde_json::{Value, json};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

const MAX_PENDING: usize = 128;

#[derive(Default)]
pub(super) struct Sizes(Arc<Mutex<Queue>>);

#[derive(Default)]
struct Queue {
    pending: VecDeque<Photo>,
    active: Option<Photo>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Photo {
    resource: String,
    revision: String,
}

impl Photo {
    fn pending(row: &Value) -> Option<Self> {
        let resource = row["path"].as_str()?.strip_prefix("ph://")?;
        if row["size"].as_i64()? != 0 {
            return None;
        }
        Some(Self {
            resource: resource.to_owned(),
            revision: plain_libs::utils::dbtime::normalize(row["updatedAt"].as_str()?).ok()?,
        })
    }

    async fn measure(&self, host: &Host) -> Option<i64> {
        host.call(
            "systemFileResource",
            json!({"operation":"size","path":format!("ph://{}", self.resource),"params":{}}),
        )
        .await
        .ok()?
        .as_i64()
        .filter(|size| *size > 0)
    }
}

impl Sizes {
    pub(super) fn schedule(&self, state: &Runtime, rows: &[Value]) {
        if *state.stop.borrow() {
            return;
        }
        let mut queue = self.0.lock().unwrap();
        for photo in rows.iter().filter_map(Photo::pending) {
            if queue.active.as_ref() == Some(&photo) || queue.pending.contains(&photo) {
                continue;
            }
            if queue.pending.len() == MAX_PENDING {
                queue.pending.pop_front();
            }
            queue.pending.push_back(photo);
        }
        if queue.active.is_some() {
            return;
        }
        let Some(photo) = queue.pending.pop_front() else {
            return;
        };
        queue.active = Some(photo.clone());
        drop(queue);

        let sizes = self.0.clone();
        let state = state.clone();
        tokio::spawn(async move { run(sizes, state, photo).await });
    }
}

async fn run(sizes: Arc<Mutex<Queue>>, state: Runtime, mut photo: Photo) {
    let mut stop = state.stop.clone();
    let mut updates = 0;
    loop {
        let size = if pending_revision(&state.db, &photo.resource).as_ref() == Some(&photo.revision)
        {
            tokio::select! {
            biased;
            _ = stop.wait_for(|stopped| *stopped) => {
                *sizes.lock().unwrap() = Queue::default();
                return;
            }
                size = photo.measure(&state.host) => size,
            }
        } else {
            None
        };
        if let Some(size) = size
            && save_size(&state.db, &photo.resource, &photo.revision, size)
        {
            updates += 1;
        }
        let next = {
            let mut queue = sizes.lock().unwrap();
            let next = queue.pending.pop_front();
            queue.active.clone_from(&next);
            next
        };
        if updates != 0 && (updates >= 16 || next.is_none()) {
            super::super::catalog_events::publish(&state.events, [DataType::Image.kind()]);
            updates = 0;
        }
        let Some(next) = next else {
            return;
        };
        photo = next;
    }
}
