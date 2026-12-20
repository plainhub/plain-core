use crate::runtime::Runtime as CoreRuntime;
use plain_libs::serde_json::json;
use std::path::PathBuf;

pub struct Temporary(pub PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub enum Conversion {
    Video3gp,
    PackageIcon,
    Png,
}

pub async fn convert(
    state: &CoreRuntime,
    conversion: Conversion,
    path: &str,
) -> plain_libs::anyhow::Result<Option<Temporary>> {
    #[cfg(test)]
    if matches!(conversion, Conversion::Png) {
        state.browser.png_attempts.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let output = Temporary(state.directory.join(format!(
        ".resource_{}",
        plain_libs::utils::uuid::Uuid::new_v4()
    )));
    let converted = match conversion {
        Conversion::Video3gp => convert_3gp(state, path, &output.0).await?,
        Conversion::PackageIcon | Conversion::Png => {
            let operation = match conversion {
                Conversion::PackageIcon => "packageIcon",
                _ => "decodePng",
            };
            crate::features::services::files::resources::read(
                &state.host,
                operation,
                path,
                json!({"output":output.0}),
            )
            .await
            .map_err(plain_libs::anyhow::Error::msg)?
            .as_bool()
                == Some(true)
        }
    };
    Ok(converted.then_some(output))
}

async fn convert_3gp(
    state: &CoreRuntime,
    path: &str,
    output: &std::path::Path,
) -> plain_libs::anyhow::Result<bool> {
    #[cfg(target_os = "android")]
    if !crate::infrastructure::platform::android::media::supports_3gp_conversion() {
        return Ok(false);
    }
    let mime =
        crate::features::services::files::resources::read(&state.host, "mime", path, json!({}))
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
    if !matches!(mime.as_str(), Some("video/3gpp" | "video/3gp")) {
        return Ok(false);
    }
    #[cfg(target_os = "android")]
    {
        let input = state
            .resources
            .read_file(path, state.stop.clone())
            .await
            .map_err(|error| plain_libs::anyhow::anyhow!(error.to_string()))?;
        crate::features::services::files::browser::encode_android_file(
            input,
            output.to_owned(),
            crate::infrastructure::platform::android::media::Operation::Convert3gp,
            state.stop.clone(),
        )
        .await
        .map_err(plain_libs::anyhow::Error::msg)
    }
    #[cfg(not(target_os = "android"))]
    {
        use tokio::io::AsyncWriteExt;
        static CONVERSIONS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
        let permit = CONVERSIONS.acquire().await?;
        let mut remaining = plain_libs::media::isobmff::MAX_3GP_INPUT_BYTES;
        let directory = state.cache.root().to_owned();
        let mut reader = state
            .resources
            .read_native(path, state.stop.clone())
            .await
            .map_err(|status| plain_libs::anyhow::anyhow!("Video source returned {status}"))?;
        let mut input = tokio::fs::File::from_std(plain_libs::temporary::tempfile_in(&directory)?);
        while let Some(chunk) = reader
            .read()
            .await
            .map_err(plain_libs::anyhow::Error::msg)?
        {
            remaining = remaining
                .checked_sub(chunk.len() as u64)
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::FileTooLarge))?;
            input.write_all(&chunk).await?;
        }
        input.flush().await?;
        let input = input.into_std().await;
        let mut file = std::fs::File::create_new(output)?;
        super::browser::media_task(move |cancel| {
            let _permit = permit;
            Ok(plain_libs::media::isobmff::convert_3gp(
                input, &mut file, &directory, cancel,
            )?)
        })
        .await
        .map_err(plain_libs::anyhow::Error::msg)
    }
}
