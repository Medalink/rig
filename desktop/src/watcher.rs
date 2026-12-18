use crate::{
    layouts::{self, Calibration},
    model::{Change, HardwareChangeEvent, PhotoAsset, PhotoStatus, RigSnapshot, now_ms},
    photos, scanner,
    telemetry::{RigTelemetry, TelemetrySampler},
    win32,
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

type Photos = HashMap<String, PhotoAsset>;
pub struct Live {
    snapshot: Mutex<RigSnapshot>,
    scanning: tokio::sync::Mutex<()>,
    downloads: tokio::sync::Semaphore,
    client: Option<reqwest::Client>,
    generation: AtomicU64,
}
impl Live {
    pub fn new(snapshot: RigSnapshot) -> Self {
        Self {
            snapshot: Mutex::new(snapshot),
            scanning: tokio::sync::Mutex::new(()),
            downloads: tokio::sync::Semaphore::new(3),
            client: photos::client(),
            generation: AtomicU64::new(0),
        }
    }
    fn snapshot(&self) -> std::sync::MutexGuard<'_, RigSnapshot> {
        self.snapshot.lock().unwrap_or_else(|p| p.into_inner())
    }
}
struct Item {
    summary: String,
    slot: Option<String>,
    percent: Option<f64>,
}
fn inventory(s: &RigSnapshot) -> BTreeMap<(&'static str, String), Item> {
    let mut map = BTreeMap::new();
    for device in s.usb_controllers.iter().flat_map(|g| &g.devices) {
        map.insert(
            ("usb", device.id.clone()),
            Item {
                summary: device.name.clone(),
                slot: None,
                percent: None,
            },
        );
    }
    for m in &s.monitors {
        map.insert(
            ("monitor", m.instance_id.clone()),
            Item {
                summary: format!("{} · {}", m.model, m.parent_gpu),
                slot: None,
                percent: None,
            },
        );
    }
    for (index, d) in s.storage.iter().enumerate() {
        let percent = d
            .used_bytes
            .zip(d.free_bytes)
            .map(|(used, free)| 100. * used as f64 / (used + free) as f64);
        let slot = s
            .slots
            .iter()
            .find(|v| v.drive_indices.contains(&index))
            .map(|v| v.id.clone());
        map.insert(
            ("storage", format!("{}-{}", d.model, d.disk_number)),
            Item {
                summary: format!("{} {}", d.friendly_name, d.drive_letters.join(", ")),
                slot,
                percent,
            },
        );
    }
    for a in &s.network {
        map.insert(
            ("network", format!("{}-{}", a.name, a.mac)),
            Item {
                summary: format!("{} {} · {} Mbps", a.name, a.status, a.link_speed_mbps),
                slot: None,
                percent: None,
            },
        );
    }
    for g in &s.gpus {
        map.insert(
            ("gpu", format!("{}-{:?}", g.pci_id, g.pci_bus)),
            Item {
                summary: format!(
                    "{} x{}",
                    g.display_name,
                    g.link_width_current.unwrap_or_default()
                ),
                slot: g.slot_id.clone(),
                percent: None,
            },
        );
    }
    map
}
fn changes(old: &RigSnapshot, new: &RigSnapshot) -> Vec<HardwareChangeEvent> {
    let mut before = inventory(old);
    let mut events = Vec::new();
    let mut add = |kind, category: &str, item: Item| {
        let summary = if let Some(percent) = item.percent {
            format!("{} · {percent:.1}% full", item.summary)
        } else {
            item.summary
        };
        events.push(HardwareChangeEvent {
            timestamp_ms: now_ms(),
            kind,
            category: category.into(),
            summary,
            slot_id: item.slot,
        })
    };
    for (key, item) in inventory(new) {
        let kind = match before.remove(&key) {
            None => Change::Added,
            Some(prev)
                if prev.summary != item.summary
                    || prev.slot != item.slot
                    || prev
                        .percent
                        .zip(item.percent)
                        .is_some_and(|(p, n)| (p - n).abs() > 1.) =>
            {
                Change::Updated
            }
            _ => continue,
        };
        add(kind, key.0, item)
    }
    for ((category, _), item) in before {
        add(Change::Removed, category, item)
    }
    events
}

#[tauri::command]
pub fn get_snapshot(app: AppHandle) -> RigSnapshot {
    app.state::<Live>().snapshot().clone()
}

#[tauri::command]
pub fn get_telemetry(app: AppHandle) -> RigTelemetry {
    app.state::<Live>().snapshot().telemetry.clone()
}

async fn update(
    app: &AppHandle,
    full: bool,
    layout: Option<Option<Calibration>>,
) -> Result<RigSnapshot, String> {
    let live = app.state::<Live>();
    let _guard = live.scanning.lock().await;
    let old = live.snapshot().clone();
    if let Some(calibration) = layout {
        layouts::save(&old, calibration).map_err(|e| e.to_string())?
    }
    let mut next = if full {
        scanner::scan().await
    } else {
        let mut current = old.clone();
        scanner::refresh_metrics(&mut current);
        crate::systems::refresh_power(&mut current.systems);
        crate::cooling::refresh_software(&mut current.cooling);
        layouts::refresh_ports(&mut current);
        current
    };
    let events = changes(&old, &next);
    next.recent_changes = events
        .iter()
        .rev()
        .chain(&old.recent_changes)
        .take(50)
        .cloned()
        .collect();
    let mut added = Vec::new();
    {
        let mut current = live.snapshot();
        if full {
            for (key, asset) in &mut next.photos {
                if let Some(value) = current.photos.get(key) {
                    asset.clone_from(value)
                } else if asset.status == PhotoStatus::Missing {
                    added.push(key.clone())
                }
            }
        } else {
            next.photos.clone_from(&current.photos);
        }
        if !full || current.telemetry.timestamp_ms > next.telemetry.timestamp_ms {
            current.telemetry.clone().apply(&mut next);
        }
        current.clone_from(&next);
    }
    for event in events {
        let _ = app.emit("rig:change", event);
    }
    let _ = app.emit("rig:snapshot", &next);
    if !added.is_empty() {
        queue(app, added)
    }
    Ok(next)
}

#[tauri::command]
pub async fn rescan_hardware(app: AppHandle) -> Result<RigSnapshot, String> {
    update(&app, true, None).await
}
#[tauri::command]
pub async fn save_board_layout(app: AppHandle, layout: Calibration) -> Result<RigSnapshot, String> {
    update(&app, true, Some(Some(layout))).await
}
#[tauri::command]
pub async fn reset_board_layout(app: AppHandle) -> Result<RigSnapshot, String> {
    update(&app, true, Some(None)).await
}

async fn download(
    app: &AppHandle,
    key: &str,
    mut previous: PhotoAsset,
    generation: u64,
) -> Result<PhotoAsset, String> {
    let live = app.state::<Live>();
    let _permit = live.downloads.acquire().await.map_err(|e| e.to_string())?;
    if live.generation.load(Ordering::Relaxed) != generation {
        return Err("Photo cache cleared".into());
    }
    let found = if let Some(client) = &live.client {
        tokio::time::timeout(Duration::from_secs(24), photos::lookup(client, key))
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let mut s = live.snapshot();
    let asset = s.photos.get_mut(key).ok_or("Part was removed")?;
    if live.generation.load(Ordering::Relaxed) != generation
        || asset.status != PhotoStatus::Fetching
    {
        return Ok(asset.clone());
    }
    previous.product_url.clone_from(&asset.product_url);
    let result = match found {
        Some((bytes, url, page)) => photos::store(
            key,
            &bytes,
            Some(url),
            asset.product_url.clone().or(page),
            false,
        ),
        None => Ok(previous.clone()),
    };
    *asset = match &result {
        Ok(value) => value.clone(),
        Err(_) if previous.url.is_some() => previous,
        Err(_) => PhotoAsset {
            status: PhotoStatus::Failed,
            ..previous
        },
    };
    let _ = app.emit("rig:snapshot", &*s);
    result
}

fn queue(app: &AppHandle, keys: Vec<String>) {
    let live = app.state::<Live>();
    let mut s = live.snapshot();
    let generation = live.generation.load(Ordering::Relaxed);
    let mut pending = Vec::new();
    for key in keys {
        if !photos::is_non_physical(&key)
            && let Some(asset) = s.photos.get_mut(&key)
            && matches!(asset.status, PhotoStatus::Missing | PhotoStatus::Failed)
        {
            pending.push((key, asset.clone()));
            asset.status = PhotoStatus::Fetching;
        }
    }
    pending.sort_by_key(|(key, _)| {
        if key == &s.board.photo_key || key == &s.board.rear_io_photo_key {
            0
        } else if key == &s.cpu.photo_key || s.gpus.iter().any(|g| g.photo_key == *key) {
            1
        } else if s.storage.iter().any(|d| d.photo_key == *key)
            || s.memory.slots.iter().any(|m| m.photo_key == *key)
            || s.monitors.iter().any(|m| m.photo_key == *key)
        {
            2
        } else {
            3
        }
    });
    drop(s);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut jobs = tokio::task::JoinSet::new();
        for (key, previous) in pending {
            if jobs.len() >= 3 {
                let _ = jobs.join_next().await;
            }
            let app = app.clone();
            jobs.spawn(async move {
                let _ = download(&app, &key, previous, generation).await;
            });
        }
        while jobs.join_next().await.is_some() {}
    });
}

#[tauri::command]
pub fn lookup_photos(app: AppHandle, keys: Option<Vec<String>>) -> Result<Photos, String> {
    let live = app.state::<Live>();
    let keys = keys.unwrap_or_else(|| live.snapshot().photos.keys().cloned().collect());
    {
        let s = live.snapshot();
        if keys
            .iter()
            .any(|k| !photos::is_non_physical(k) && !s.photos.contains_key(k))
        {
            return Err("Unknown photo key".into());
        }
    }
    queue(&app, keys);
    Ok(live.snapshot().photos.clone())
}
#[tauri::command]
pub async fn refresh_part_photo(app: AppHandle, key: String) -> Result<PhotoAsset, String> {
    let live = app.state::<Live>();
    let (previous, generation) = {
        let mut s = live.snapshot();
        let asset = s.photos.get_mut(&key).ok_or("Unknown photo key")?;
        if asset.status == PhotoStatus::Fetching {
            return Ok(asset.clone());
        }
        let old = asset.clone();
        asset.status = PhotoStatus::Fetching;
        (old, live.generation.load(Ordering::Relaxed))
    };
    download(&app, &key, previous, generation).await
}
#[tauri::command]
pub async fn set_custom_photo(
    app: AppHandle,
    key: String,
    bytes: Vec<u8>,
    product_url: Option<String>,
) -> Result<PhotoAsset, String> {
    let link = validated_link(product_url).await?;
    change_photo(&app, &key, |asset| {
        *asset = photos::store(
            &key,
            &bytes,
            None,
            link.or_else(|| asset.product_url.clone()),
            true,
        )?;
        Ok(())
    })
}

fn change_photo(
    app: &AppHandle,
    key: &str,
    change: impl FnOnce(&mut PhotoAsset) -> Result<(), String>,
) -> Result<PhotoAsset, String> {
    let live = app.state::<Live>();
    let mut s = live.snapshot();
    let asset = s.photos.get_mut(key).ok_or("Unknown photo key")?;
    change(asset)?;
    let result = asset.clone();
    let _ = app.emit("rig:snapshot", &*s);
    Ok(result)
}

async fn validated_link(url: Option<String>) -> Result<Option<String>, String> {
    match url {
        Some(link) => Ok(Some(photos::validate_public_https_url(&link).await?.into())),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn set_product_link(
    app: AppHandle,
    key: String,
    url: Option<String>,
) -> Result<PhotoAsset, String> {
    let link = validated_link(url).await?;
    change_photo(&app, &key, |asset| photos::set_link(&key, asset, link))
}

#[tauri::command]
pub async fn open_product_link(url: String) -> Result<(), String> {
    let url = photos::validate_public_https_url(&url).await?;
    win32::open_https_url(&url)
}

#[tauri::command]
pub async fn set_photo_from_url(
    app: AppHandle,
    key: String,
    url: String,
) -> Result<PhotoAsset, String> {
    let live = app.state::<Live>();
    if !live.snapshot().photos.contains_key(&key) {
        return Err("Unknown photo key".into());
    }
    let generation = live.generation.load(Ordering::Relaxed);
    let client = live.client.as_ref().ok_or("HTTPS unavailable")?;
    let _permit = live.downloads.acquire().await.map_err(|e| e.to_string())?;
    let url = photos::validate_public_https_url(&url).await?;
    let submission = photos::submitted(client, url, key.ends_with("-rear-io")).await?;
    let link_only = matches!(submission, photos::Submitted::LinkOnly(_));
    let result = change_photo(&app, &key, |asset| {
        if generation != live.generation.load(Ordering::Relaxed) {
            return Err("Photo cache cleared".into());
        }
        match submission {
            photos::Submitted::Photo {
                bytes,
                source,
                page,
            } => {
                *asset = photos::store(
                    &key,
                    &bytes,
                    Some(source),
                    page.or_else(|| asset.product_url.clone()),
                    true,
                )?;
                Ok(())
            }
            photos::Submitted::LinkOnly(page) => photos::set_link(&key, asset, Some(page)),
        }
    })?;
    if link_only {
        return Err("Product link saved. The site blocked access or had no usable photo. Paste a direct image URL or upload a local photo.".into());
    }
    Ok(result)
}
#[tauri::command]
pub async fn clear_photo_cache(app: AppHandle) -> Result<(), String> {
    let live = app.state::<Live>();
    let mut s = live.snapshot();
    photos::clear().map_err(|e| e.to_string())?;
    live.generation.fetch_add(1, Ordering::Relaxed);
    for asset in s.photos.values_mut() {
        *asset = PhotoAsset::default()
    }
    let _ = app.emit("rig:snapshot", &*s);
    Ok(())
}
pub fn start(app: AppHandle) -> std::io::Result<()> {
    let keys = app
        .state::<Live>()
        .snapshot()
        .photos
        .iter()
        .filter(|(_, v)| v.status == PhotoStatus::Missing)
        .map(|(k, _)| k.clone())
        .collect();
    queue(&app, keys);
    let meter = app.clone();
    std::thread::Builder::new()
        .name("rig-telemetry".into())
        .spawn(move || {
            let mut sampler = TelemetrySampler::new();
            let interval = Duration::from_secs(2);
            let mut last = Instant::now();
            loop {
                std::thread::sleep(interval.saturating_sub(last.elapsed()));
                last = Instant::now();
                let live = meter.state::<Live>();
                let nvidia = live
                    .snapshot()
                    .gpus
                    .iter()
                    .any(|g| g.vendor_name == "NVIDIA");
                let reading = tauri::async_runtime::block_on(sampler.sample(nvidia));
                let telemetry = {
                    let mut snapshot = live.snapshot();
                    if reading.timestamp_ms <= snapshot.telemetry.timestamp_ms {
                        continue;
                    }
                    reading.apply(&mut snapshot);
                    snapshot.telemetry.clone()
                };
                let _ = meter.emit("rig:telemetry", telemetry);
            }
        })?;
    std::thread::Builder::new()
        .name("rig-hardware".into())
        .spawn(move || {
            let (tx, rx) = mpsc::sync_channel(1);
            let subscription = win32::subscribe(tx);
            let interval = Duration::from_secs(15);
            let mut last = Instant::now();
            loop {
                let full = match rx.recv_timeout(interval.saturating_sub(last.elapsed())) {
                    Ok(()) => {
                        while rx.recv_timeout(Duration::from_millis(500)).is_ok() {}
                        true
                    }
                    Err(RecvTimeoutError::Timeout) => subscription.is_none(),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                let _ = tauri::async_runtime::block_on(update(&app, full, None));
                last = Instant::now();
            }
        })?;
    Ok(())
}
