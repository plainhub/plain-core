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
                let endpoints = device
                    .ips
                    .iter()
                    .filter_map(|ip| ip.parse::<IpAddr>().ok().map(|address| (address, device.port)));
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
struct Entry {
    device: Device,
    generation: String,
    seen: Instant,
    age: Duration,
}
#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
    order: Vec<String>,
    revision: u64,
    lan: bool,
    ble: bool,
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
            for entry in s.entries.values_mut() {
                entry.generation = plain_libs::utils::uuid::Uuid::new_v4().into_string();
            }
        }
        s.lan = lan;
        s.ble = ble;
        if s.entries.is_empty() && (lan || ble) {
            let now = Instant::now();
            for d in cached.into_iter().take(512) {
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
                s.order.push(device.id.clone());
                s.entries.insert(
                    device.id.clone(),
                    Entry {
                        device,
                        generation: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
                        seen: now,
                        age: Duration::from_secs(age),
                    },
                );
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
        if let Some(old) = s.entries.get(&device.id) {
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
            if s.entries.len() >= 512 {
                let id = s
                    .entries
                    .iter()
                    .min_by_key(|(_, e)| e.seen)
                    .map(|(id, _)| id.clone())
                    .unwrap();
                s.entries.remove(&id);
                s.order.retain(|v| v != &id);
            }
            s.order.push(device.id.clone());
        }
        s.entries.insert(
            device.id.clone(),
            Entry {
                device,
                generation: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
                seen: now,
                age: Duration::ZERO,
            },
        );
        s.revision += 1;
        Ok(())
    }
    pub fn contains(&self, id: &str) -> bool {
        self.0.lock().unwrap().entries.contains_key(id)
    }

    pub(crate) fn get(&self, id: &str) -> Option<Device> {
        self.0
            .lock()
            .unwrap()
            .entries
            .get(id)
            .map(|entry| entry.device.clone())
    }

    pub fn snapshot(&self) -> Snapshot {
        let s = self.0.lock().unwrap();
        Snapshot {
            revision: s.revision,
            devices: s
                .order
                .iter()
                .filter_map(|id| s.entries.get(id).map(|e| e.device.clone()))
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
            let e = s.entries.get_mut(&probe.device.id).unwrap();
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
            s.entries.remove(&probe.device.id);
            s.order.retain(|v| v != &probe.device.id);
        }
        s.revision += 1;
        Ok(true)
    }
}
#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/discovery/nearby_devices.rs"]
mod tests;
