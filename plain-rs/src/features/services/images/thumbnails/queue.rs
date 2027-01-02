use super::{CoreRuntime, Request, TaggedBytes, Thumbnails};
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::Mutex,
};
use tokio::sync::{Notify, watch};

type Output = Result<Option<TaggedBytes>, String>;
type Reply = Option<Output>;

pub(crate) struct Generation {
    pub(super) request: Request,
    pub(super) key: String,
    pub(super) cached: PathBuf,
    pub(super) source: super::SourceVersion,
}

pub(super) enum Job {
    Thumbnail(Generation),
    Photo { key: String, request: Request },
    #[cfg(feature = "runtime-media")]
    ThumbHash {
        path: String,
        video: bool,
        size: u64,
    },
}

impl Job {
    fn large_preview(&self) -> bool {
        matches!(self, Self::Thumbnail(job)
            if job.request.short_edge.is_some_and(|edge| edge > super::THUMBNAIL_SIZE))
    }

    // Large JPEG scans use every core. For serial still-image decoders,
    // one tile can make progress without filling all available slots.
    fn can_share_with_tile(&self) -> bool {
        let Self::Thumbnail(job) = self else { return false };
        matches!(plain_libs::utils::mime::mime_from_ext(&job.request.path),
            "image/png" | "image/webp" | "image/heic"
            | "image/avif" | "image/tiff" | "image/bmp")
    }

    fn key(&self) -> &str {
        match self {
            Self::Thumbnail(request) => &request.key,
            Self::Photo { key, .. } => key,
            #[cfg(feature = "runtime-media")]
            Self::ThumbHash { path, .. } => path,
        }
    }
}

type Order = (bool, u64, Reverse<u64>);

struct Entry {
    reply: watch::Sender<Reply>,
    queued_order: Option<Order>,
}

#[derive(Default)]
struct Pending {
    jobs: BTreeMap<Order, Job>,
    sequence: u64,
    replies: HashMap<String, Entry>,
}

impl Pending {
    fn take_next(&mut self, tile_slot_free: bool) -> Option<Job> {
        let entry = self.jobs.last_entry()?;
        if !tile_slot_free && !entry.get().large_preview() {
            return None;
        }
        Some(entry.remove())
    }
}

#[derive(Default)]
pub(in crate::features::services::images) struct Queue {
    pending: Mutex<Pending>,
    ready: Notify,
}

struct Waiting<'a> {
    queue: &'a Queue,
    key: String,
    receiver: Option<watch::Receiver<Reply>>,
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        let receiver = self.receiver.take().unwrap();
        let mut pending = self.queue.pending.lock().unwrap();
        let Some(entry) = pending.replies.get(&self.key) else {
            return;
        };
        let same_channel = receiver.same_channel(&entry.reply.subscribe());
        drop(receiver);
        if same_channel && entry.reply.receiver_count() == 0 {
            if let Some(order) = entry.queued_order {
                pending.jobs.remove(&order);
                pending.replies.remove(&self.key);
            }
        }
    }
}

impl Queue {
    pub(super) async fn submit(&self, job: Job, access_order: u64) -> Output {
        let key = job.key().to_owned();
        let receiver = {
            let mut pending = self.pending.lock().unwrap();
            let Pending {
                jobs,
                replies,
                sequence,
            } = &mut *pending;
            if let Some(entry) = replies.get_mut(&key) {
                if let Some(previous) = entry
                    .queued_order
                    .filter(|previous| previous.1 < access_order)
                {
                    let previous_job = jobs.remove(&previous).unwrap();
                    let order = (previous.0, access_order, previous.2);
                    jobs.insert(order, previous_job);
                    entry.queued_order = Some(order);
                }
                drop(job);
                entry.reply.subscribe()
            } else {
                let (sender, receiver) = watch::channel(None);
                let order = (job.large_preview(), access_order, Reverse(*sequence));
                *sequence += 1;
                replies.insert(
                    key.clone(),
                    Entry {
                        reply: sender,
                        queued_order: Some(order),
                    },
                );
                jobs.insert(order, job);
                receiver
            }
        };
        let mut waiting = Waiting {
            queue: self,
            key,
            receiver: Some(receiver),
        };
        self.ready.notify_one();
        let reply = waiting.receiver.as_mut().unwrap();
        reply.changed().await.map_err(|_| "Rust core stopped")?;
        reply.borrow_and_update().as_ref().unwrap().clone()
    }

    pub(super) async fn run(state: CoreRuntime) {
        let workers = state.thumbnails.workers();
        #[cfg(feature = "media")]
        let capacity = plain_libs::media::thumbnails::admission::global().workers();
        #[cfg(not(feature = "media"))]
        let capacity = workers;
        let mut stop = state.stop.clone();
        let mut running = FuturesUnordered::new();
        let mut preview_shares_tile = None;
        loop {
            let ready = state.thumbnails.queue.ready.notified();
            tokio::pin!(ready);
            ready.as_mut().enable();
            if *stop.borrow() {
                break;
            }
            let allow_tile = preview_shares_tile == Some(true) && running.len() == 1 && workers >= 3;
            if (preview_shares_tile.is_none() || allow_tile) && running.len() < capacity {
                let mut pending = state.thumbnails.queue.pending.lock().unwrap();
                // Never run two previews or jump past a newer selection.
                if !(allow_tile && pending.jobs.last_key_value().is_some_and(|(_, j)| j.large_preview()))
                    && let Some(job) = pending.take_next(running.len() < workers)
                {
                    let entry = pending.replies.get_mut(job.key()).unwrap();
                    entry.queued_order = None;
                    if entry.reply.receiver_count() == 0 {
                        pending.replies.remove(job.key());
                    } else {
                        if job.large_preview() {
                            preview_shares_tile = Some(job.can_share_with_tile());
                        }
                        running.push(Self::complete(&state, job));
                    }
                    continue;
                }
            }
            tokio::select! {
                _ = stop.wait_for(|value| *value) => break,
                Some(was_preview) = running.next(), if !running.is_empty() => {
                    if was_preview {
                        preview_shares_tile = None;
                    }
                },
                _ = ready => {},
            }
        }
        while running.next().await.is_some() {}
        let mut pending = state.thumbnails.queue.pending.lock().unwrap();
        pending.jobs.clear();
        pending.replies.clear();
    }

    async fn complete(state: &CoreRuntime, job: Job) -> bool {
        let result = match &job {
            Job::Thumbnail(request) => Thumbnails::generate(state, request).await,
            Job::Photo { request, .. } => super::decode_sdk(state, request, false)
                .await.map(|bytes| bytes.map(TaggedBytes::new)),
            #[cfg(feature = "runtime-media")]
            Job::ThumbHash { path, video, size } => {
                plain_libs::media::thumbnails::render_thumb_hash(path, *video, *size)
                    .await
                    .map(|hash| hash.map(TaggedBytes::new))
                    .map_err(|error| error.to_string())
            }
        };
        let reply = state
            .thumbnails
            .queue
            .pending
            .lock()
            .unwrap()
            .replies
            .remove(job.key())
            .unwrap();
        let _ = reply.reply.send(Some(result));
        job.large_preview()
    }

    #[cfg(any(test, feature = "test-seams"))]
    pub(in crate::features::services::images) fn waiting(&self) -> usize {
        self.pending
            .lock()
            .unwrap()
            .replies
            .values()
            .map(|entry| entry.reply.receiver_count())
            .sum()
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/images/thumbnails/queue.rs"]
mod tests;
