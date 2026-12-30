use std::sync::{Arc, Mutex, Weak, mpsc};

// Only overlapping workers share decoded pixels. The last worker releases both buffers.
struct Decode<I, T> {
    input: I,
    output: Mutex<Option<Arc<T>>>,
}

pub(super) struct Decodes<I, T>(Mutex<Vec<Weak<Decode<I, T>>>>);

impl<I: PartialEq, T> Decodes<I, T> {
    pub(super) const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    fn join(&self, input: I) -> Arc<Decode<I, T>> {
        let mut active = self.0.lock().unwrap();
        active.retain(|job| job.strong_count() != 0);
        if let Some(job) = active
            .iter()
            .filter_map(Weak::upgrade)
            .find(|job| job.input == input)
        {
            return job;
        }
        let job = Arc::new(Decode {
            input,
            output: Mutex::default(),
        });
        active.push(Arc::downgrade(&job));
        job
    }

    pub(super) fn run(
        &self,
        input: I,
        decode: impl FnOnce(&I) -> crate::anyhow::Result<T>,
    ) -> crate::anyhow::Result<Arc<T>> {
        let job = self.join(input);
        let mut output = job.output.lock().unwrap();
        if let Some(decoded) = output.as_ref() {
            return Ok(decoded.clone());
        }
        let decoded = Arc::new(decode(&job.input)?);
        *output = Some(decoded.clone());
        Ok(decoded)
    }
}

type Job = Box<dyn FnOnce() + Send>;

pub(super) struct Workers {
    sender: mpsc::Sender<Job>,
}

impl Workers {
    pub(super) fn new(count: usize) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        for index in 0..count {
            let receiver = receiver.clone();
            std::thread::Builder::new()
                .name(format!("thumbnail-{index}"))
                .spawn(move || {
                    loop {
                        let job = receiver.lock().unwrap().recv();
                        match job {
                            Ok(job) => job(),
                            Err(_) => break,
                        }
                    }
                })?;
        }
        Ok(Self { sender })
    }

    pub(super) async fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce() -> T + Send + 'static,
    ) -> crate::anyhow::Result<T> {
        let (sender, receiver) = tokio::sync::oneshot::channel();
        self.sender
            .send(Box::new(move || {
                if sender.is_closed() {
                    return;
                }
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).map_err(|panic| {
                        let message = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or("unknown panic payload");
                        crate::anyhow::anyhow!("thumbnail worker panicked: {message}")
                    });
                let _ = sender.send(result);
            }))
            .map_err(|_| crate::anyhow::anyhow!("thumbnail workers stopped"))?;
        receiver.await?
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/thumbnails/workers.rs"]
mod tests;
