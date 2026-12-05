use crate::host::Host;
use crate::management_socket;
use crate::storage;
use plain_libs::anyhow::{Result, anyhow};
use plain_rs::features::access::AccessFeature;
use plain_rs::features::capability::Capability;
use plain_rs::features::prefs::pref_keys::API_PERMISSIONS;
use plain_rs::infrastructure::host::startup::StarterData;
use plain_rs::infrastructure::platform::system::consts::AppPaths;
use plain_server::server::{ContentServer, PairingApproval};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub struct Options {
    pub media_directories: Vec<PathBuf>,
    pub web_root: Option<PathBuf>,
    #[cfg(test)]
    pub file_index_defaults: Option<plain_rs::features::files::index_scope::Defaults>,
}

pub struct Service {
    core: Arc<ContentServer>,
    host: tokio::task::JoinHandle<Result<(), String>>,
    management: Option<management_socket::Service>,
    #[cfg(target_os = "linux")]
    watcher: Option<plain_rs::infrastructure::platform::linux::mounts::automount::Watcher>,
}

impl Service {
    pub async fn start(paths: &AppPaths, options: Options) -> Result<Self> {
        crate::bootstrap::initialize_tls();
        let mut config = plain_rs::infrastructure::platform::startup::config();
        config.starter_data = Some(StarterData::welcome_only());
        let core = Arc::new(
            ContentServer::open_with_config(
                &paths.data_dir,
                &paths.cache_dir,
                config,
                PairingApproval::FollowPasswordLogin,
            )
            .map_err(plain_libs::anyhow::Error::msg)?,
        );
        #[cfg(test)]
        if let Some(defaults) = options.file_index_defaults.clone() {
            core.runtime()
                .media_scans
                .set_defaults(defaults)
                .map_err(plain_libs::anyhow::Error::msg)?;
        }
        let prefs = core
            .shared_preferences()
            .map_err(plain_libs::anyhow::Error::msg)?;
        plain_libs::anyhow::ensure!(
            plain_rs::features::prefs::security::password_credential(&prefs)?.is_some(),
            "Admin password is not configured. Run plainapp passwd before starting the service."
        );
        plain_rs::features::prefs::security::configure_password_login(&prefs)?;
        let mut permissions = prefs
            .get::<Vec<AccessFeature>>(API_PERMISSIONS)?
            .unwrap_or_default();
        for feature in AccessFeature::FILE_FEATURES {
            if !permissions.contains(&feature) {
                permissions.push(feature);
            }
        }
        prefs.set(API_PERMISSIONS, permissions)?;
        storage::configure_index(&core.runtime().db, &options.media_directories)?;
        let log_file =
            plain_rs::infrastructure::platform::system::log::default_log_file(&paths.data_dir);
        plain_rs::infrastructure::platform::system::log::set_file(&log_file)?;
        core.set_log_file(&log_file)
            .map_err(plain_libs::anyhow::Error::msg)?;
        let runtime = Arc::new(Host::new(core.clone(), capabilities));
        let host = tokio::spawn(runtime.run());
        let mut service = Self {
            core,
            host,
            management: None,
            #[cfg(target_os = "linux")]
            watcher: None,
        };
        if let Err(error) = service.start_services(paths, options).await {
            service.shutdown().await;
            return Err(error);
        }
        Ok(service)
    }

    async fn start_services(&mut self, paths: &AppPaths, options: Options) -> Result<()> {
        self.management = management_socket::Service::start(&self.core).await?;
        if self.management.is_some() {
            log::info!(
                "Use plainapp login requests with the same data directory to approve Web access"
            );
        }
        #[cfg(target_os = "linux")]
        if plain_libs::platform::unix::is_root() {
            let store = self.core.runtime().store.get()?;
            let events =
                storage::event_sink(&self.core, None).map_err(plain_libs::anyhow::Error::msg)?;
            let mount_store = store.clone();
            let mount_events = events.clone();
            tokio::task::spawn_blocking(move || {
                plain_rs::infrastructure::platform::linux::mounts::automount::ensure_mounted_usb_volumes(
                    &mount_store,
                    &mount_events,
                )
            })
            .await??;
            self.watcher = Some(
                plain_rs::infrastructure::platform::linux::mounts::automount::Watcher::start(
                    store, events,
                ),
            );
        }
        *self
            .core
            .runtime()
            .tls_identity
            .write()
            .map_err(|_| anyhow!("TLS identity configuration unavailable"))? =
            plain_rs::infrastructure::tls_identity::IdentitySource::Pem {
                certificate: paths.tls_cert.clone(),
                key: paths.tls_key.clone(),
            };
        if let Some(root) = options.web_root {
            plain_libs::anyhow::ensure!(
                root.is_dir(),
                "Web directory does not exist: {}",
                root.display()
            );
            self.core.set_web_root(&root.to_string_lossy());
        }
        let ports = self
            .core
            .start_configured_public()
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        log::info!("HTTP server listening on :{}", ports.0);
        log::info!("HTTPS server listening on :{}", ports.1);
        Ok(())
    }

    pub async fn wait(&mut self) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(watcher) = &mut self.watcher {
            return tokio::select! {
                result = management_socket::wait(&mut self.management) => result,
                result = &mut self.host => {
                    result.map_err(plain_libs::anyhow::Error::from)?.map_err(plain_libs::anyhow::Error::msg)?;
                    Err(anyhow!("Headless host session stopped"))
                }
                result = watcher.wait() => {
                    result?;
                    Err(anyhow!("Mount watcher stopped"))
                }
            };
        }
        tokio::select! {
            result = management_socket::wait(&mut self.management) => result,
            result = &mut self.host => {
                result?.map_err(plain_libs::anyhow::Error::msg)?;
                Err(anyhow!("Headless host session stopped"))
            }
        }
    }

    pub async fn shutdown(self) {
        #[cfg(target_os = "linux")]
        if let Some(watcher) = self.watcher {
            if let Err(error) = watcher.shutdown().await {
                log::error!("storage watcher stopped: {error}");
            }
        }
        self.core.stop_core().await;
        if let Some(management) = self.management {
            if let Err(error) = management.shutdown().await {
                log::error!("Local management service stopped: {error}");
            }
        }
        if !self.host.is_finished() {
            let _ = self.host.await;
        }
    }
}

const CLI: &[Capability] = &[
    Capability::MediaScan,
    Capability::AppUpdates,
    Capability::HttpServer,
];

#[cfg(target_os = "linux")]
const CLI_LINUX: &[Capability] = &[Capability::AppRelaunch];

fn capabilities() -> Vec<Capability> {
    let mut capabilities = CLI.to_vec();
    capabilities.extend(plain_rs::features::services::files::media_action_io::capabilities());
    #[cfg(target_os = "linux")]
    {
        capabilities.extend_from_slice(CLI_LINUX);
        capabilities.extend(has_command("lsblk").then_some(Capability::DiskManager));
    }
    capabilities
}

#[cfg(target_os = "linux")]
fn has_command(command: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|path| {
            let executable = path.join(command);
            executable.is_file()
        })
    })
}

#[cfg(test)]
#[path = "../../tests/plain-cli/unit/service.rs"]
mod tests;
