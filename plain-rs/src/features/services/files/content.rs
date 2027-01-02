use super::docs_preview;
use crate::features::services::files::links;
use crate::features::services::files::previews;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::serde_json::json;
use plain_libs::utils::http::TaggedBytes;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum Size {
    #[serde(rename = "XS")]
    ExtraSmall,
    #[serde(rename = "SM")]
    Small,
    #[serde(rename = "LG")]
    Large,
}

impl Size {
    fn edge(self) -> u32 {
        match self {
            Self::ExtraSmall => 128,
            Self::Small => crate::features::services::images::thumbnails::THUMBNAIL_SIZE,
            Self::Large => 1024,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::ExtraSmall => "XS",
            Self::Small => "SM",
            Self::Large => "LG",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Action {
    Describe,
    Preview,
    Download,
    Probe,
    Transcode,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Describe => "DESCRIBE",
            Self::Preview => "PREVIEW",
            Self::Download => "DOWNLOAD",
            Self::Probe => "PROBE",
            Self::Transcode => "TRANSCODE",
        }
    }
}

pub struct Options {
    pub access_order: u64,
    pub action: Action,
    pub size: Option<Size>,
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub starts_view: bool,
}

pub enum Content {
    Video {
        reader: plain_libs::media::isobmff::VideoPreview,
        mime: &'static str,
        name: String,
    },
    File {
        path: PathBuf,
        mime: String,
        name: String,
        download: bool,
    },
    Temporary {
        file: previews::Temporary,
        mime: &'static str,
        name: Option<String>,
    },
    Resource {
        path: String,
        name: Option<String>,
        download: bool,
    },
    Codec(String),
    Markdown {
        text: String,
        name: String,
    },
    Thumbnail {
        bytes: Result<Option<TaggedBytes>, crate::features::services::images::thumbnails::Error>,
        name: String,
    },
    NotFound,
    Directory,
    TranscodingUnavailable,
}

pub fn thumbnail_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        "image/gif"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

enum Preview {
    Directory,
    Original,
    Video(Option<plain_libs::media::isobmff::VideoPreview>),
    Other,
}

fn has_image_brand(file: &mut std::fs::File) -> std::io::Result<bool> {
    use std::io::Read;
    let mut header = [0; 12];
    file.read_exact(&mut header)?;
    Ok(&header[4..8] == b"ftyp"
        && matches!(&header[8..], b"heic" | b"heix" | b"hevc" | b"hevx" | b"avif"))
}

pub async fn read(
    state: &CoreRuntime,
    file: links::File,
    options: Options,
) -> plain_libs::anyhow::Result<Content> {
    read_content(state, file, options, false).await
}

pub async fn read_http(
    state: &CoreRuntime,
    file: links::File,
    options: Options,
) -> plain_libs::anyhow::Result<Content> {
    read_content(state, file, options, true).await
}

async fn read_content(
    state: &CoreRuntime,
    file: links::File,
    options: Options,
    stream_video: bool,
) -> plain_libs::anyhow::Result<Content> {
    let download = options.action == Action::Download;
    let preview = options.action == Action::Preview;
    let links::File {
        path,
        media_id,
        name,
    } = file;
    let filename = if name.is_empty() {
        path.rsplit('/').next().unwrap_or_default()
    } else {
        &name
    };
    if path.contains("!zip!/") {
        let cached = state
            .archives
            .preview(&state.file_platform, path.clone())
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        let filename = if name.is_empty() {
            path.trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default()
        } else {
            &name
        };
        if preview
            && options.size.is_none()
            && let Some(format) = docs_preview::Format::from_name(filename)
        {
            return docs_preview::read(state, &cached.to_string_lossy(), format)
                .await
                .map(|text| Content::Markdown {
                    text,
                    name: filename.to_owned(),
                });
        }
        return Ok(Content::File {
            mime: plain_libs::utils::mime::mime_from_ext(&cached.to_string_lossy()).to_owned(),
            path: cached,
            name: filename.to_owned(),
            download,
        });
    }
    if path.starts_with("content://") || path.starts_with("ph://") {
        if preview
            && path.starts_with("ph://")
            && let Some(size) = options.size
            && (size != Size::Large || {
                let mime = plain_libs::utils::mime::mime_from_ext(filename);
                mime.starts_with("image/") && mime != "image/gif"
            })
        {
            return Ok(Content::Thumbnail {
                bytes: state
                    .thumbnails
                    .photo(path.clone(), size.edge(), options.access_order)
                    .await,
                name: filename.to_owned(),
            });
        }
        if options.action == Action::Probe {
            return read_codec(state, &path).await;
        }
        if options.action == Action::Transcode {
            return Ok(Content::TranscodingUnavailable);
        }

        if preview && options.size.is_some() && path.starts_with("content://") {
            let mime = super::resources::read(&state.host, "mime", &path, json!({}))
                .await
                .map_err(plain_libs::anyhow::Error::msg)?;
            if mime.as_str().is_some_and(|value| value.starts_with("audio/"))
                || plain_libs::utils::mime::mime_from_ext(filename).starts_with("audio/")
            {
                let cover = crate::features::services::audio::covers::read(
                    &state.resources, state.cache.root(), &path,
                )
                .await
                .map_err(plain_libs::anyhow::Error::msg)?;
                return Ok(match cover {
                    Some(bytes) => Content::Thumbnail {
                        bytes: Ok(Some(TaggedBytes::new(bytes))),
                        name: filename.to_owned(),
                    },
                    None => Content::NotFound,
                });
            }
        }

        if preview && options.size.is_none() {
            let mut format = docs_preview::Format::from_name(filename);
            if format.is_none() && path.starts_with("content://") {
                let mime = super::resources::read(&state.host, "mime", &path, json!({}))
                    .await
                    .map_err(plain_libs::anyhow::Error::msg)?;
                format = mime.as_str().and_then(docs_preview::Format::from_mime);
            }
            if let Some(format) = format {
                return docs_preview::read(state, &path, format).await.map(|text| {
                    Content::Markdown {
                        text,
                        name: filename.to_owned(),
                    }
                });
            }
        }
        if !download
            && path.starts_with("content://")
            && let Some(file) =
                previews::convert(state, previews::Conversion::Video3gp, &path).await?
        {
            return Ok(Content::Temporary {
                file,
                mime: "video/mp4",
                name: None,
            });
        }
        return Ok(Content::Resource {
            name: download.then(|| filename.to_owned()),
            path,
            download,
        });
    }
    if let Some(package) = path.strip_prefix("pkgicon://") {
        return Ok(
            match previews::convert(state, previews::Conversion::PackageIcon, package).await? {
                Some(file) => Content::Temporary {
                    file,
                    mime: "application/octet-stream",
                    name: None,
                },
                None => Content::NotFound,
            },
        );
    }
    let mime = plain_libs::utils::mime::mime_from_ext(&path);
    let inspect_path = path.clone();
    let full_video = preview && options.size.is_none() && mime.starts_with("video/");
    let kind = match tokio::task::spawn_blocking(move || -> std::io::Result<Preview> {
        let metadata = std::fs::metadata(&inspect_path)?;
        if metadata.is_dir() {
            return Ok(Preview::Directory);
        }
        if full_video && metadata.is_file() {
            let mut file = std::fs::File::open(&inspect_path)?;
            if metadata.len() < 12 || !has_image_brand(&mut file)? {
                let reader = if stream_video && matches!(mime, "video/mp4" | "video/quicktime" | "video/3gpp") {
                    plain_libs::media::isobmff::VideoPreview::from_file(file)
                } else {
                    None
                };
                return Ok(Preview::Video(reader));
            }
        }
        if mime == "image/x-icon"
            || (preview && options.size.is_none() && mime == "image/gif")
            || (preview
                && mime.starts_with("image/")
                && mime != "image/jpeg"
                && plain_libs::filesystem::image_format::is_animated_image_or_svg(
                    std::path::Path::new(&inspect_path),
                ))
        {
            return Ok(Preview::Original);
        }
        Ok(Preview::Other)
    })
    .await?
    {
        Ok(Preview::Directory) => return Ok(Content::Directory),
        Ok(kind) => kind,
        Err(_) => return Ok(Content::NotFound),
    };
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if options.starts_view && !matches!(options.size, Some(Size::ExtraSmall | Size::Small)) {
        state.file_platform.recent_files.add(&path);
    }
    if preview
        && options.size.is_none()
        && let Some(format) = docs_preview::Format::from_name(filename)
    {
        return docs_preview::read(state, &path, format)
            .await
            .map(|text| Content::Markdown {
                text,
                name: filename.to_owned(),
            });
    }
    if options.action == Action::Probe {
        return read_codec(state, &path).await;
    }
    if options.action == Action::Transcode && !mime.starts_with("video/") {
        return Ok(Content::TranscodingUnavailable);
    }
    if !download && !matches!(kind, Preview::Original) {
        if let Some(size) = options.size {
            let short_edge = size.edge();
            let bytes = state
                .thumbnails
                .get_exact(
                    state,
                    crate::features::services::images::thumbnails::Request {
                        access_order: Some(options.access_order),
                        path: path.clone(),
                        width: short_edge * 2,
                        height: short_edge * 2,
                        center_crop: false,
                        short_edge: Some(short_edge),
                        file_id: media_id,
                        file_name: plain_libs::utils::query::url_encode(filename),
                    },
                )
                .await;
            return Ok(Content::Thumbnail {
                bytes,
                name: filename.to_owned(),
            });
        }
        if matches!(kind, Preview::Other)
            && let Some(file) = previews::convert(state, previews::Conversion::Png, &path).await?
        {
            return Ok(Content::Temporary {
                file,
                mime: "image/png",
                name: Some(filename.to_owned()),
            });
        }
        if mime == "video/mp4" || (preview && matches!(mime, "video/quicktime" | "video/3gpp")) {
            if options.action == Action::Transcode {
                let codec = crate::features::services::files::resources::read(
                    &state.host,
                    "probe",
                    &path,
                    json!({}),
                )
                .await
                .map_err(plain_libs::anyhow::Error::msg)?;
                if matches!(codec.as_str(), Some("hvc1" | "hev1")) {
                    return Ok(
                        match state
                            .browser
                            .convert(
                                &path,
                                crate::features::services::files::browser::Operation::Transcode,
                            )
                            .await
                        {
                            Ok(Some(path)) => Content::File {
                                path,
                                mime: mime.into(),
                                name: filename.to_owned(),
                                download: false,
                            },
                            _ => Content::TranscodingUnavailable,
                        },
                    );
                }
            }
            if let Preview::Video(Some(reader)) = kind {
                return Ok(Content::Video {
                    reader,
                    mime,
                    name: filename.to_owned(),
                });
            }
            if let Some(path) = state
                .browser
                .convert(
                    &path,
                    crate::features::services::files::browser::Operation::Remux,
                )
                .await
                .map_err(plain_libs::anyhow::Error::msg)?
            {
                return Ok(Content::File {
                    path,
                    mime: mime.into(),
                    name: filename.to_owned(),
                    download: false,
                });
            }
        }
    }
    Ok(Content::File {
        path: PathBuf::from(&path),
        mime: mime.into(),
        name: filename.to_owned(),
        download,
    })
}

async fn read_codec(state: &CoreRuntime, path: &str) -> plain_libs::anyhow::Result<Content> {
    let codec =
        crate::features::services::files::resources::read(&state.host, "probe", path, json!({}))
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
    Ok(Content::Codec(
        codec
            .as_str()
            .unwrap_or_default()
            .chars()
            .filter(|ch| ch.is_alphanumeric())
            .collect(),
    ))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/content.rs"]
mod tests;
