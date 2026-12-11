use super::pairing_code;
use crate::features::peers::pairing::sessions::RESPONSE_TIMEOUT;
use crate::infrastructure::transport::lan::{self, Interface};
use plain_libs::anyhow::{Result, ensure};
use plain_libs::chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

pub(crate) const MAX_AGE: plain_libs::chrono::Duration = plain_libs::chrono::Duration::hours(24);
const MAX_DISCOVERED: usize = 512;
const MAX_SCANNED: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum DiscoveryMethod {
    Lan,
    Ble,
    Qr,
}

impl DiscoveryMethod {
    pub fn is_lan(self) -> bool {
        matches!(self, Self::Lan)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub ips: Vec<String>,
    pub port: u16,
    pub remote_access: bool,
    pub signature_public_key: String,
    pub device_type: crate::features::chat::enums::DeviceType,
    pub version: String,
    pub platform: String,
    #[serde(rename = "lastSeen")]
    pub last_seen_at: String,
    #[serde(default)]
    pub discovery_methods: Vec<DiscoveryMethod>,
}
impl Device {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.id.is_empty() && self.id.len() <= 256,
            "Invalid nearby identity"
        );
        ensure!(
            self.ips.len() <= 64 && !self.discovery_methods.is_empty(),
            "Invalid nearby facts"
        );
        ensure!(
            plain_libs::chrono::DateTime::parse_from_rfc3339(&self.last_seen_at).is_ok(),
            "Invalid nearby time"
        );
        Ok(())
    }
    pub fn cache(&self) -> crate::infrastructure::db::DNearbyDeviceCache {
        crate::infrastructure::db::DNearbyDeviceCache {
            id: self.id.clone(),
            name: self.name.clone(),
            ips: self.ips.clone(),
            port: self.port,
            remote_access: self.remote_access,
            signature_public_key: self.signature_public_key.clone(),
            device_type: self.device_type,
            version: self.version.clone(),
            platform: self.platform.clone(),
            last_seen_at: self.last_seen_at.clone(),
        }
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub revision: u64,
    pub devices: Vec<Device>,
}
impl Snapshot {
    pub fn visible_devices(self, interfaces: &[Interface]) -> Vec<(Device, String)> {
        let cutoff = Utc::now() - MAX_AGE;
        let mut recent: Vec<_> = self
            .devices
            .into_iter()
            .filter_map(|device| {
                let last_seen = DateTime::parse_from_rfc3339(&device.last_seen_at).ok()?;
                (last_seen >= cutoff).then_some((last_seen, device))
            })
            .collect();
        recent.sort_by(|(left_time, left), (right_time, right)| {
            (Reverse(left_time), &left.id).cmp(&(Reverse(right_time), &right.id))
        });
        let mut seen = HashSet::new();
        recent
            .into_iter()
            .filter_map(|(_, device)| {
                if device.discovery_methods == [DiscoveryMethod::Qr] {
                    let best_ip = lan::best(&device.ips, interfaces);
                    return Some((device, best_ip));
                }
                let endpoints = device.ips.iter().filter_map(|ip| {
                    ip.parse::<IpAddr>()
                        .ok()
                        .map(|address| (address, device.port))
                });
                if endpoints.clone().any(|endpoint| seen.contains(&endpoint)) {
                    return None;
                }
                seen.extend(endpoints);
                let best_ip = lan::best(&device.ips, interfaces);
                Some((device, best_ip))
            })
            .collect()
    }
}
#[derive(Clone)]
pub struct Probe {
    pub device: Device,
    generation: String,
    cache_seen: Option<String>,
}
struct Observation {
    device: Device,
    generation: String,
    seen: Instant,
    age: Duration,
}

#[derive(Clone)]
pub(crate) struct ScannedQr {
    pub ips: Vec<String>,
    pub port: u16,
    pub fingerprint: String,
    scanned_at: Instant,
    last_seen_at: String,
}
impl ScannedQr {
    fn active_at(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.scanned_at) < RESPONSE_TIMEOUT
    }

    pub(crate) fn expired(&self) -> bool {
        !self.active_at(Instant::now())
    }

    fn preview(&self, id: &str, advertised: Option<&Device>) -> Device {
        Device {
            id: id.into(),
            name: advertised
                .map(|device| &device.name)
                .filter(|name| !name.is_empty())
                .unwrap_or(&self.ips[0])
                .clone(),
            ips: self.ips.clone(),
            port: self.port,
            remote_access: advertised.is_some_and(|device| device.remote_access),
            signature_public_key: String::new(),
            device_type: advertised
                .map(|device| device.device_type)
                .unwrap_or(crate::features::chat::enums::DeviceType::Unknown),
            version: String::new(),
            platform: String::new(),
            last_seen_at: self.last_seen_at.clone(),
            discovery_methods: vec![DiscoveryMethod::Lan, DiscoveryMethod::Qr],
        }
    }
}

#[derive(Default)]
struct Entry {
    observed: Option<Observation>,
    scanned: Option<ScannedQr>,
}
impl Entry {
    fn snapshot_device(&self, id: &str, now: Instant) -> Option<Device> {
        let scanned = self.scanned.as_ref().filter(|code| code.active_at(now));
        if let Some(observed) = &self.observed {
            let mut device = observed.device.clone();
            if scanned.is_some() && !device.discovery_methods.contains(&DiscoveryMethod::Qr) {
                device.discovery_methods.push(DiscoveryMethod::Qr);
            }
            Some(device)
        } else {
            scanned.map(|code| {
                let mut device = code.preview(id, None);
                device.discovery_methods = vec![DiscoveryMethod::Qr];
                device
            })
        }
    }
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    order: Vec<String>,
    revision: u64,
    lan: bool,
    ble: bool,
}
impl State {
    fn entry(&mut self, id: &str) -> &mut Entry {
        self.entries.entry(id.into()).or_insert_with(|| {
            self.order.push(id.into());
            Entry::default()
        })
    }

    fn remove_empty(&mut self, id: &str) {
        if self
            .entries
            .get(id)
            .is_some_and(|entry| entry.observed.is_none() && entry.scanned.is_none())
        {
            self.entries.remove(id);
            self.order.retain(|value| value != id);
        }
    }
}

#[derive(Default)]
pub struct Devices(Mutex<State>);
impl Devices {
    pub fn forget(&self, id: &str) -> bool {
        let mut s = self.0.lock().unwrap();
        if s.entries.remove(id).is_none() {
            return false;
        }
        s.order.retain(|v| v != id);
        s.revision += 1;
        true
    }
    pub fn active(&self) -> bool {
        let s = self.0.lock().unwrap();
        s.lan || s.ble
    }
    pub fn scanning(
        &self,
        lan: bool,
        ble: bool,
        cached: Vec<crate::infrastructure::db::DNearbyDeviceCache>,
    ) -> Result<()> {
        self.scanning_modes(Some(lan), Some(ble), cached)
    }
    pub fn scanning_modes(
        &self,
        lan: Option<bool>,
        ble: Option<bool>,
        cached: Vec<crate::infrastructure::db::DNearbyDeviceCache>,
    ) -> Result<()> {
        let mut s = self.0.lock().unwrap();
        let lan = lan.unwrap_or(s.lan);
        let ble = ble.unwrap_or(s.ble);
        if s.lan != lan || s.ble != ble {
            for observed in s
                .entries
                .values_mut()
                .filter_map(|entry| entry.observed.as_mut())
            {
                observed.generation = plain_libs::utils::uuid::Uuid::new_v4().into_string();
            }
        }
        s.lan = lan;
        s.ble = ble;
        if (lan || ble) && s.entries.values().all(|entry| entry.observed.is_none()) {
            let now = Instant::now();
            for d in cached.into_iter().take(MAX_DISCOVERED) {
                let age = plain_libs::chrono::DateTime::parse_from_rfc3339(&d.last_seen_at)
                    .map(|t| {
                        (plain_libs::chrono::Utc::now() - t.with_timezone(&plain_libs::chrono::Utc))
                            .num_seconds()
                            .max(0) as u64
                    })
                    .unwrap_or(61)
                    .min(86400 * 365);
                let device = Device {
                    id: d.id,
                    name: d.name,
                    ips: d.ips,
                    port: d.port,
                    device_type: d.device_type,
                    version: d.version,
                    platform: d.platform,
                    last_seen_at: d.last_seen_at,
                    remote_access: d.remote_access,
                    signature_public_key: d.signature_public_key,
                    discovery_methods: vec![DiscoveryMethod::Lan],
                };
                let entry = s.entry(&device.id);
                entry.observed = Some(Observation {
                    device,
                    generation: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
                    seen: now,
                    age: Duration::from_secs(age),
                });
            }
            s.revision += 1;
        }
        Ok(())
    }
    pub fn observe(&self, device: Device) -> Result<()> {
        self.observe_at(device, Instant::now(), true)
    }
    pub(crate) fn observe_cached_ble(&self, device: Device) -> Result<()> {
        self.observe_at(device, Instant::now(), false)
    }
    #[cfg(test)]
    pub(crate) fn seen_at(&self, device: Device, now: Instant) -> Result<()> {
        self.observe_at(device, now, true)
    }
    fn observe_at(&self, mut device: Device, now: Instant, fresh: bool) -> Result<()> {
        device.validate()?;
        let mut s = self.0.lock().unwrap();
        if let Some(old) = s
            .entries
            .get(&device.id)
            .and_then(|entry| entry.observed.as_ref())
        {
            if !fresh {
                device = Device {
                    last_seen_at: device.last_seen_at,
                    discovery_methods: device.discovery_methods,
                    ..old.device.clone()
                };
            }
            let mut ips = old.device.ips.clone();
            for ip in &device.ips {
                if !ips.contains(ip) {
                    ips.push(ip.clone());
                }
            }
            ips.truncate(64);
            device.ips = ips;
            let mut methods = old.device.discovery_methods.clone();
            for method in &device.discovery_methods {
                if !methods.contains(method) {
                    methods.push(*method);
                }
            }
            device.discovery_methods = methods;
            if plain_libs::chrono::DateTime::parse_from_rfc3339(&old.device.last_seen_at)?
                > plain_libs::chrono::DateTime::parse_from_rfc3339(&device.last_seen_at)?
            {
                device.last_seen_at = old.device.last_seen_at.clone();
            }
        } else {
            let discovered = s.entries.iter().filter_map(|(id, entry)| {
                entry.observed.as_ref().map(|observed| (id, observed.seen))
            });
            if discovered.clone().count() >= MAX_DISCOVERED {
                let id = discovered.min_by_key(|(_, seen)| *seen).unwrap().0.clone();
                s.entries.get_mut(&id).unwrap().observed = None;
                s.remove_empty(&id);
            }
        }
        let entry = s.entry(&device.id);
        entry.observed = Some(Observation {
            device,
            generation: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
            seen: now,
            age: Duration::ZERO,
        });
        s.revision += 1;
        Ok(())
    }
    pub fn contains_discovered(&self, id: &str) -> bool {
        self.0
            .lock()
            .unwrap()
            .entries
            .get(id)
            .is_some_and(|entry| entry.observed.is_some())
    }

    pub(crate) fn discovered(&self, id: &str) -> Option<Device> {
        self.0
            .lock()
            .unwrap()
            .entries
            .get(id)
            .and_then(|entry| entry.observed.as_ref())
            .map(|observed| observed.device.clone())
    }

    pub fn scan_pairing_qr(&self, code: &str) -> Result<Device> {
        self.scan_pairing_qr_at(code, Instant::now())
    }

    fn scan_pairing_qr_at(&self, code: &str, now: Instant) -> Result<Device> {
        let pairing_code::Payload {
            device_id,
            ips,
            port,
            signature_public_key_fingerprint,
        } = pairing_code::parse(code)?;
        let mut state = self.0.lock().unwrap();
        let mut scanned_count = 0;
        state.entries.retain(|_, entry| {
            if entry
                .scanned
                .as_ref()
                .is_some_and(|scanned| !scanned.active_at(now))
            {
                entry.scanned = None;
            }
            scanned_count += usize::from(entry.scanned.is_some());
            entry.observed.is_some() || entry.scanned.is_some()
        });
        let state = &mut *state;
        state.order.retain(|id| state.entries.contains_key(id));
        ensure!(
            scanned_count < MAX_SCANNED
                || state
                    .entries
                    .get(&device_id)
                    .is_some_and(|entry| entry.scanned.is_some()),
            "Pairing capacity exceeded"
        );
        let scanned = ScannedQr {
            ips,
            port,
            fingerprint: signature_public_key_fingerprint,
            scanned_at: now,
            last_seen_at: crate::infrastructure::db::now_iso(),
        };
        let entry = state.entry(&device_id);
        let preview = scanned.preview(
            &device_id,
            entry.observed.as_ref().map(|observed| &observed.device),
        );
        entry.scanned = Some(scanned);
        state.revision += 1;
        Ok(preview)
    }

    pub(crate) fn pairing(&self, id: &str) -> (Option<Device>, Option<ScannedQr>) {
        self.0
            .lock()
            .unwrap()
            .entries
            .get(id)
            .map_or((None, None), |entry| {
                (
                    entry.observed.as_ref().map(|record| record.device.clone()),
                    entry.scanned.clone(),
                )
            })
    }

    pub(crate) fn finish_qr_pairing(&self, id: &str, scanned: &ScannedQr) {
        let mut state = self.0.lock().unwrap();
        if let Some(entry) = state.entries.get_mut(id)
            && entry
                .scanned
                .as_ref()
                .is_some_and(|current| current.scanned_at == scanned.scanned_at)
        {
            entry.scanned = None;
            state.remove_empty(id);
            state.revision += 1;
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        self.snapshot_at(Instant::now())
    }

    fn snapshot_at(&self, now: Instant) -> Snapshot {
        let s = self.0.lock().unwrap();
        Snapshot {
            revision: s.revision,
            devices: s
                .order
                .iter()
                .filter_map(|id| {
                    s.entries
                        .get(id)
                        .and_then(|entry| entry.snapshot_device(id, now))
                })
                .collect(),
        }
    }
    pub fn stale(&self, db: &crate::infrastructure::db::Db) -> Result<Vec<Probe>> {
        self.stale_at(db, Instant::now())
    }
    fn stale_at(&self, db: &crate::infrastructure::db::Db, now: Instant) -> Result<Vec<Probe>> {
        let s = self.0.lock().unwrap();
        if !(s.lan || s.ble) {
            return Ok(vec![]);
        }
        let cached: HashMap<_, _> = crate::infrastructure::db::chat_store::nearby::all(db)?
            .into_iter()
            .map(|d| (d.id, d.last_seen_at))
            .collect();
        Ok(s.entries
            .values()
            .filter_map(|entry| entry.observed.as_ref())
            .filter(|e| {
                now.saturating_duration_since(e.seen).saturating_add(e.age)
                    > Duration::from_secs(60)
            })
            .map(|e| Probe {
                device: e.device.clone(),
                generation: e.generation.clone(),
                cache_seen: cached.get(&e.device.id).cloned(),
            })
            .collect())
    }
    pub fn verified(
        &self,
        db: &crate::infrastructure::db::Db,
        probe: &Probe,
        alive: bool,
    ) -> Result<bool> {
        let mut s = self.0.lock().unwrap();
        if !(s.lan || s.ble)
            || !s
                .entries
                .get(&probe.device.id)
                .and_then(|entry| entry.observed.as_ref())
                .is_some_and(|e| e.generation == probe.generation)
        {
            return Ok(false);
        }
        let cached = crate::infrastructure::db::chat_store::nearby::all(db)?
            .into_iter()
            .find(|d| d.id == probe.device.id);
        if cached.as_ref().map(|d| &d.last_seen_at) != probe.cache_seen.as_ref() {
            return Ok(false);
        }
        if alive {
            let e = s
                .entries
                .get_mut(&probe.device.id)
                .unwrap()
                .observed
                .as_mut()
                .unwrap();
            e.seen = Instant::now();
            e.age = Duration::ZERO;
            e.generation = plain_libs::utils::uuid::Uuid::new_v4().into_string();
        } else {
            let updated = db.delete_cached_nearby_device_if_last_seen_matches(
                &probe.device.id,
                probe.cache_seen.as_deref().unwrap_or(""),
            )?;
            if cached.is_some() && !updated {
                return Ok(false);
            }
            s.entries.get_mut(&probe.device.id).unwrap().observed = None;
            s.remove_empty(&probe.device.id);
        }
        s.revision += 1;
        Ok(true)
    }
}
#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/discovery/nearby_devices.rs"]
mod tests;
