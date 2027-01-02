use super::*;
use futures_util::poll;

fn job(key: impl Into<String>) -> Job {
    Job::Thumbnail(Generation {
        request: Request {
            path: "/photo.jpg".into(),
            width: 256,
            height: 256,
            center_crop: true,
            short_edge: None,
            file_id: String::new(),
            file_name: String::new(),
            access_order: None,
        },
        key: key.into(),
        cached: PathBuf::new(),
        source: super::super::SourceVersion {
            size: 0,
            modified: std::time::SystemTime::UNIX_EPOCH,
        },
    })
}

#[tokio::test]
async fn newest_requests_run_first_and_reaccess_promotes_one_shared_job() {
    let queue = Queue::default();
    let mut first = Box::pin(queue.submit(job("first"), 1));
    let mut second = Box::pin(queue.submit(job("second"), 2));
    let mut third = Box::pin(queue.submit(job("third"), 3));
    assert!(poll!(&mut first).is_pending());
    assert!(poll!(&mut second).is_pending());
    assert!(poll!(&mut third).is_pending());
    assert_eq!(
        queue
            .pending
            .lock()
            .unwrap()
            .jobs
            .values()
            .rev()
            .map(|job| job.key())
            .collect::<Vec<_>>(),
        ["third", "second", "first"]
    );
    let mut reaccess = Box::pin(queue.submit(job("first"), 4));
    assert!(poll!(&mut reaccess).is_pending());
    let bytes = TaggedBytes::new(b"shared image".as_slice());
    {
        let mut pending = queue.pending.lock().unwrap();
        assert_eq!(
            pending
                .jobs
                .values()
                .rev()
                .map(|job| job.key())
                .collect::<Vec<_>>(),
            ["first", "third", "second"]
        );
        assert_eq!(pending.replies.len(), 3);
        for (_, entry) in pending.replies.drain() {
            entry.reply.send(Some(Ok(Some(bytes.clone())))).unwrap();
        }
    }
    for result in [first.await, second.await, third.await, reaccess.await] {
        let shared = result.unwrap().unwrap();
        assert_eq!(shared.as_ptr(), bytes.as_ptr());
        assert_eq!(shared.etag().as_ptr(), bytes.etag().as_ptr());
    }
}

#[tokio::test]
async fn newest_access_keeps_all_2000_older_pending_requests() {
    let queue = Queue::default();
    let mut older = Vec::new();
    for index in 0..2000 {
        let mut job = Box::pin(queue.submit(job(format!("old-{index}")), index));
        assert!(poll!(&mut job).is_pending());
        older.push(job);
    }
    let mut newest = Box::pin(queue.submit(job("current-page"), 2000));
    assert!(poll!(&mut newest).is_pending());
    let pending = queue.pending.lock().unwrap();
    assert_eq!(pending.jobs.len(), 2001);
    assert_eq!(
        pending.jobs.last_key_value().unwrap().1.key(),
        "current-page"
    );
    assert_eq!(pending.replies.len(), 2001);
    for index in 0..2000 {
        assert!(pending.replies.contains_key(&format!("old-{index}")));
    }
}

#[tokio::test]
async fn delayed_old_file_lookups_cannot_overtake_a_new_page_or_demote_a_reaccess() {
    let queue = Queue::default();
    let mut newer = Box::pin(queue.submit(job("new-page"), 2));
    let mut delayed = Box::pin(queue.submit(job("old-page"), 1));
    assert!(poll!(&mut newer).is_pending());
    assert!(poll!(&mut delayed).is_pending());
    assert_eq!(
        queue
            .pending
            .lock()
            .unwrap()
            .jobs
            .last_key_value()
            .unwrap()
            .1
            .key(),
        "new-page"
    );
    let mut reaccess = Box::pin(queue.submit(job("old-page"), 4));
    assert!(poll!(&mut reaccess).is_pending());
    let mut older_duplicate = Box::pin(queue.submit(job("old-page"), 0));
    assert!(poll!(&mut older_duplicate).is_pending());
    let pending = queue.pending.lock().unwrap();
    assert_eq!(pending.jobs.len(), 2);
    assert_eq!(pending.jobs.last_key_value().unwrap().1.key(), "old-page");
    assert_eq!(pending.jobs.last_key_value().unwrap().0.1, 4);
}

#[tokio::test]
async fn only_the_last_disconnected_subscriber_removes_a_pending_job() {
    let queue = Queue::default();
    let mut first = Box::pin(queue.submit(job("photo"), 1));
    let mut second = Box::pin(queue.submit(job("photo"), 2));
    assert!(poll!(&mut first).is_pending());
    assert!(poll!(&mut second).is_pending());
    drop(first);
    assert_eq!(queue.waiting(), 1);
    assert_eq!(queue.pending.lock().unwrap().jobs.len(), 1);
    drop(second);
    let pending = queue.pending.lock().unwrap();
    assert!(pending.jobs.is_empty());
    assert!(pending.replies.is_empty());
}

#[tokio::test]
async fn disconnecting_an_active_job_keeps_it_available_for_reaccess() {
    let queue = Queue::default();
    let mut first = Box::pin(queue.submit(job("photo"), 1));
    assert!(poll!(&mut first).is_pending());
    {
        let mut pending = queue.pending.lock().unwrap();
        pending.jobs.pop_last().unwrap();
        pending.replies.get_mut("photo").unwrap().queued_order = None;
    }
    drop(first);
    let mut reaccess = Box::pin(queue.submit(job("photo"), 2));
    assert!(poll!(&mut reaccess).is_pending());
    let mut pending = queue.pending.lock().unwrap();
    assert!(pending.jobs.is_empty());
    pending
        .replies
        .remove("photo")
        .unwrap()
        .reply
        .send(Some(Ok(None)))
        .unwrap();
    drop(pending);
    assert!(reaccess.await.unwrap().is_none());
}

#[tokio::test]
async fn dropping_an_old_reply_does_not_remove_a_new_job_for_the_same_key() {
    let queue = Queue::default();
    let mut old = Box::pin(queue.submit(job("photo"), 1));
    assert!(poll!(&mut old).is_pending());
    {
        let mut pending = queue.pending.lock().unwrap();
        pending.jobs.pop_last().unwrap();
        pending
            .replies
            .remove("photo")
            .unwrap()
            .reply
            .send(Some(Ok(None)))
            .unwrap();
    }
    let mut new = Box::pin(queue.submit(job("photo"), 2));
    assert!(poll!(&mut new).is_pending());
    drop(old);
    assert_eq!(queue.waiting(), 1);
    assert_eq!(queue.pending.lock().unwrap().jobs.len(), 1);
    drop(new);
    assert!(queue.pending.lock().unwrap().jobs.is_empty());
}

#[tokio::test]
async fn foreground_promotes_one_request_without_losing_parallel_background_jobs() {
    let queue = Queue::default();
    let mut one = Box::pin(queue.submit(job("first-cover"), 0));
    let mut two = Box::pin(queue.submit(job("second-cover"), 0));
    let mut three = Box::pin(queue.submit(job("remaining-item"), 0));
    assert!(poll!(&mut one).is_pending());
    assert!(poll!(&mut two).is_pending());
    assert!(poll!(&mut three).is_pending());
    let (jobs, replies) = {
        let pending = queue.pending.lock().unwrap();
        (pending.jobs.len(), pending.replies.len())
    };
    assert_eq!(jobs, 3);
    assert_eq!(replies, 3);

    let mut visible = Box::pin(queue.submit(job("second-cover"), 2));
    assert!(poll!(&mut visible).is_pending());
    assert_eq!(
        queue
            .pending
            .lock()
            .unwrap()
            .jobs
            .values()
            .rev()
            .map(|job| job.key())
            .collect::<Vec<_>>(),
        ["second-cover", "first-cover", "remaining-item"],
    );
    drop(one);
    assert_eq!(queue.pending.lock().unwrap().jobs.len(), 2);
    drop(two);
    assert_eq!(queue.pending.lock().unwrap().jobs.len(), 2);
    drop(visible);
    assert_eq!(queue.pending.lock().unwrap().jobs.len(), 1);
    drop(three);
    assert!(queue.pending.lock().unwrap().jobs.is_empty());
}

#[tokio::test]
async fn large_preview_precedes_even_reaccessed_tiles_and_cancels_cleanly() {
    let queue = Queue::default();
    let mut large = job("large");
    let Job::Thumbnail(ref mut lg) = large else {
        unreachable!()
    };
    lg.request.short_edge = Some(1024);
    let mut preview = Box::pin(queue.submit(large, 1));
    let mut tile = Box::pin(queue.submit(job("tile"), 2));
    let mut reaccess = Box::pin(queue.submit(job("tile"), 3));
    assert!(poll!(&mut preview).is_pending());
    assert!(poll!(&mut tile).is_pending());
    assert!(poll!(&mut reaccess).is_pending());
    let next = || {
        queue
            .pending
            .lock()
            .unwrap()
            .jobs
            .values()
            .next_back()
            .unwrap()
            .key()
            .to_owned()
    };
    assert_eq!(next(), "large");
    drop(preview);
    assert_eq!(next(), "tile");
}

#[test]
fn reserved_slot_only_takes_the_selected_preview() {
    let mut pending = Pending::default();
    pending.jobs.insert((false, 2, Reverse(0)), job("tile"));
    assert!(pending.take_next(false).is_none());
    let mut preview = job("preview");
    let Job::Thumbnail(ref mut lg) = preview else {
        unreachable!()
    };
    lg.request.short_edge = Some(1024);
    pending.jobs.insert((true, 1, Reverse(1)), preview);
    assert_eq!(pending.take_next(false).unwrap().key(), "preview");
    assert!(pending.take_next(false).is_none());
    assert_eq!(pending.take_next(true).unwrap().key(), "tile");
}

#[test]
fn only_serial_still_formats_share_a_tile_during_preview() {
    for ext in ["jpeg", "JPG", "gif", "mp4", "png", "HEIF", "heic", "avif", "webp", "tif", "bmp"] {
        let mut preview = job("selection");
        let Job::Thumbnail(ref mut lg) = preview else { unreachable!() };
        lg.request.short_edge = Some(1024);
        lg.request.path = format!("/photo.{ext}");
        assert_eq!(preview.can_share_with_tile(), !matches!(ext, "jpeg" | "JPG" | "gif" | "mp4"));
    }
}
