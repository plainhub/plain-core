use crate::features::media::images::indexing::Embedded;
use crate::features::media::images::indexing::Image;
use crate::features::media::images::indexing::Page;
use crate::features::media::images::indexing::Provider;
use crate::features::media::images::indexing::Snapshot;
use crate::infrastructure::error::DomainError;
use crate::infrastructure::error::DomainResult;
use crate::infrastructure::host::bridge::Host;
use plain_libs::serde_json::{Value, json};
use serde::de::DeserializeOwned;
use std::sync::Arc;
pub struct ImageProvider {
    catalog: Option<Arc<crate::infrastructure::db::Db>>,
    resources: Arc<crate::infrastructure::host::resources::NativeResources>,
    cache: std::path::PathBuf,
    host: Arc<Host>,
    runtime: tokio::runtime::Handle,
    ended: bool,
    encoder: Option<Arc<dyn plain_libs::ai_image_search::embedding::ImageEncoder>>,
}
impl ImageProvider {
    pub fn new(
        host: Arc<Host>,
        resources: Arc<crate::infrastructure::host::resources::NativeResources>,
        cache: std::path::PathBuf,
        encoder: Option<Arc<dyn plain_libs::ai_image_search::embedding::ImageEncoder>>,
        db: Arc<crate::infrastructure::db::Db>,
        system_catalog: bool,
    ) -> Self {
        Self {
            catalog: (!system_catalog).then_some(db),
            host,
            resources,
            cache,
            runtime: tokio::runtime::Handle::current(),
            ended: false,
            encoder,
        }
    }

    pub fn finish(&mut self) {
        if self.ended {
            return;
        }
        self.ended = true;
        if let Some(encoder) = &self.encoder {
            encoder.release();
        }
    }

    fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> DomainResult<T> {
        let value = self
            .runtime
            .block_on(self.host.call(method, params))
            .map_err(DomainError::Other)?;
        plain_libs::serde_json::from_value(value)
            .map_err(|e| DomainError::Other(format!("invalid image index host response: {e}")))
    }

    fn prepare(
        &self,
        encoder: Arc<dyn plain_libs::ai_image_search::embedding::ImageEncoder>,
        item: &Image,
    ) -> DomainResult<Option<Vec<f32>>> {
        self.prepare_with(encoder, item, |source, output| {
            self.runtime
                .block_on(crate::features::services::files::resources::read(
                    &self.host,
                    "decodePng",
                    &source.to_string_lossy(),
                    json!({"output": output}),
                ))
        })
    }

    fn prepare_with(
        &self,
        encoder: Arc<dyn plain_libs::ai_image_search::embedding::ImageEncoder>,
        item: &Image,
        decode: impl FnOnce(&std::path::Path, &std::path::Path) -> Result<Value, String>,
    ) -> DomainResult<Option<Vec<f32>>> {
        let mut staged = None;
        let resource = item.path.starts_with("ph://") || item.path.starts_with("content://");
        let pixels = if resource {
            let source_encoder = encoder.clone();
            let cache = self.cache.clone();
            let (pixels, temporary) = self
                .runtime
                .block_on(crate::features::services::files::input::read_source(
                    &self.resources,
                    &self.cache,
                    &item.path,
                    move |reader| {
                        let pixels = source_encoder.prepare_reader(reader)?;
                        let temporary = if pixels.is_none() {
                            use std::io::{Seek, SeekFrom};
                            reader
                                .seek(SeekFrom::Start(0))
                                .map_err(|error| error.to_string())?;
                            std::fs::create_dir_all(&cache).map_err(|error| error.to_string())?;
                            let mut temporary = plain_libs::temporary::NamedTempFile::new_in(cache)
                                .map_err(|error| error.to_string())?;
                            std::io::copy(reader, &mut temporary)
                                .map_err(|error| error.to_string())?;
                            Some(temporary)
                        } else {
                            None
                        };
                        Ok((pixels, temporary))
                    },
                ))
                .map_err(DomainError::Other)?;
            staged = temporary;
            pixels
        } else {
            encoder
                .prepare_image(std::path::Path::new(&item.path))
                .map_err(DomainError::Other)?
        };
        if pixels.is_some() || self.catalog.is_some() {
            return Ok(pixels);
        }
        std::fs::create_dir_all(&self.cache)
            .map_err(|error| DomainError::Other(error.to_string()))?;
        let output = plain_libs::temporary::NamedTempFile::new_in(&self.cache)
            .map_err(|error| DomainError::Other(error.to_string()))?;
        let source = staged
            .as_ref()
            .map(|file| file.path())
            .unwrap_or_else(|| std::path::Path::new(&item.path));
        let decoded = decode(source, output.path()).map_err(DomainError::Other)?;
        if decoded != Value::Bool(true) {
            return Ok(None);
        }
        encoder
            .prepare_image(output.path())
            .map_err(DomainError::Other)
    }
}

fn inference_group_size(images: usize, cpus: usize) -> usize {
    let limit = plain_libs::media::thumbnail_limits::workers(cpus).clamp(4, 8);
    // Balance the groups so a short final group does not leave most workers idle.
    let images = images.max(1);
    images.div_ceil(images.div_ceil(limit))
}

impl Provider for ImageProvider {
    fn resolve(&mut self, revision: &str, ids: &[String]) -> DomainResult<Vec<Image>> {
        if let Some(db) = &self.catalog {
            return crate::infrastructure::db::image_catalog::resolve(db, revision, ids);
        }
        self.call(
            "imageCatalogResolve",
            json!({"revision":revision,"ids":ids}),
        )
    }
    fn snapshot(&mut self) -> DomainResult<Snapshot> {
        if let Some(db) = &self.catalog {
            return crate::infrastructure::db::image_catalog::snapshot(db);
        }
        self.call("imageCatalogSnapshot", json!({}))
    }
    fn page(&mut self, revision: &str, cursor: &str, limit: usize) -> DomainResult<Page> {
        if let Some(db) = &self.catalog {
            return crate::infrastructure::db::image_catalog::page(db, revision, cursor, limit);
        }
        self.call(
            "imageCatalogPage",
            json!({"revision":revision,"cursor":cursor,"limit":limit}),
        )
    }
    fn embed(&mut self, revision: &str, items: &[Image]) -> DomainResult<Embedded> {
        self.verify(revision)?;
        let encoder = self
            .encoder
            .as_ref()
            .ok_or_else(|| DomainError::Other("Image encoder unavailable".into()))?;
        let mut embedded = Embedded {
            items: Vec::new(),
            skipped_ids: Vec::new(),
        };
        let cpus = std::thread::available_parallelism().map_or(1, usize::from);
        for group in items.chunks(inference_group_size(items.len(), cpus)) {
            let mut images = Vec::with_capacity(group.len());
            let mut pixels = Vec::with_capacity(group.len());
            for item in group {
                match self.prepare(encoder.clone(), item)? {
                    Some(input) => {
                        images.push(item);
                        pixels.push(input);
                    }
                    None => embedded.skipped_ids.push(item.id.clone()),
                }
            }
            if images.is_empty() {
                continue;
            }
            let vectors = encoder.encode_images(pixels).map_err(DomainError::Other)?;
            if vectors.len() != images.len() {
                return Err(DomainError::Other("Invalid image embedding count".into()));
            }
            embedded
                .items
                .extend(images.into_iter().zip(vectors).map(|(item, embedding)| {
                    crate::features::media::images::embeddings::EmbeddingInput {
                        id: item.id.clone(),
                        path: item.path.clone(),
                        embedding,
                    }
                }));
        }
        self.verify(revision)?;
        Ok(embedded)
    }
    fn verify(&mut self, revision: &str) -> DomainResult<()> {
        if let Some(db) = &self.catalog {
            return crate::infrastructure::db::image_catalog::verify(db, revision);
        }
        let verified: bool = self.call("imageCatalogVerify", json!({"revision":revision}))?;
        if !verified {
            return Err(DomainError::Other(
                "image catalog verification failed".into(),
            ));
        }
        Ok(())
    }
}
impl Drop for ImageProvider {
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/images/index/provider.rs"]
mod tests;
