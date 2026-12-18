mod catalog;
mod html;
mod search;
mod web;
use crate::{
    layouts::local_root,
    model::{PhotoAsset, PhotoStatus, RigSnapshot, SlotRect, slug},
};
pub use catalog::is_non_physical;
use fleet_media::Image;
use html::{blocked, extract_images_from_html};
use reqwest::{Client, Url};
pub use search::lookup;
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::PathBuf,
};
use tauri::http::{Response, header};
use web::{Access, FetchError, fetch};
pub use web::{client, validate_public_https_url};

const MAX: usize = 12 * 1024 * 1024;
const PREFIX: &str = "rig-photo://localhost/";
type Index = HashMap<String, PhotoAsset>;

fn validate(bytes: &[u8]) -> Option<(&'static str, u32, u32)> {
    if bytes.len() > MAX {
        return None;
    }
    let ext = match fleet_media::sniff(bytes)? {
        Image::Jpeg => "jpg",
        Image::Png => "png",
        Image::WebP => "webp",
    };
    let (w, h) = fleet_media::dimensions(bytes)?;
    (w >= 80 && h >= 80 && fleet_media::within_pixels(w, h, 40_000_000)).then_some((ext, w, h))
}
fn dir() -> io::Result<PathBuf> {
    Ok(local_root()?.join("cache").join("photos"))
}
fn filename(name: &str) -> bool {
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem.len() <= 128
        && stem
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
        && matches!(ext, "png" | "jpg" | "webp")
}
fn read_photo(name: &str) -> Option<(Vec<u8>, &'static str)> {
    if !filename(name) {
        return None;
    }
    let path = dir().ok()?.join(name);
    let metadata = path.symlink_metadata().ok()?;
    if metadata.is_symlink() || metadata.len() > MAX as u64 {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let (ext, _, _) = validate(&bytes)?;
    if name.rsplit('.').next() != Some(ext) {
        return None;
    }
    Some((
        bytes,
        match ext {
            "png" => "image/png",
            "webp" => "image/webp",
            _ => "image/jpeg",
        },
    ))
}
pub fn serve(path: &str) -> Response<Vec<u8>> {
    let Some((bytes, mime)) = path.strip_prefix('/').and_then(read_photo) else {
        return Response::builder()
            .status(404)
            .body(Vec::new())
            .unwrap_or_default();
    };
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "public, max-age=3600")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(bytes)
        .unwrap_or_default()
}
fn index() -> Index {
    dir()
        .ok()
        .and_then(|d| fs::read(d.join("index.json")).ok())
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default()
}
fn file_of(asset: &PhotoAsset) -> Option<&str> {
    asset
        .url
        .as_deref()?
        .strip_prefix(PREFIX)
        .filter(|s| filename(s))
}
pub fn initialize(s: &mut RigSnapshot) {
    let mut cached = index();
    let keys = [
        &s.board.photo_key,
        &s.board.rear_io_photo_key,
        &s.cpu.photo_key,
    ]
    .into_iter()
    .chain(s.memory.slots.iter().map(|v| &v.photo_key))
    .chain(s.gpus.iter().map(|v| &v.photo_key))
    .chain(s.storage.iter().map(|v| &v.photo_key))
    .chain(s.monitors.iter().map(|v| &v.photo_key))
    .chain(
        s.usb_controllers
            .iter()
            .flat_map(|g| g.devices.iter().map(|v| &v.photo_key)),
    );
    for key in keys.filter(|k| !is_non_physical(k)) {
        s.photos.entry(key.clone()).or_insert_with(|| {
            cached
                .remove(key)
                .map(|asset| {
                    if file_of(&asset).and_then(read_photo).is_some() {
                        asset
                    } else {
                        PhotoAsset {
                            product_url: asset.product_url,
                            ..Default::default()
                        }
                    }
                })
                .unwrap_or_default()
        });
    }
}
fn save_index(root: &std::path::Path, map: &Index) -> io::Result<()> {
    fs::create_dir_all(root)?;
    fs::write(root.join("index.tmp"), serde_json::to_vec(map)?)?;
    fs::rename(root.join("index.tmp"), root.join("index.json"))
}

pub fn set_link(key: &str, asset: &mut PhotoAsset, link: Option<String>) -> Result<(), String> {
    let root = dir().map_err(|e| e.to_string())?;
    let mut map = index();
    let mut entry = asset.clone();
    entry.product_url.clone_from(&link);
    if entry.status == PhotoStatus::Fetching {
        entry.status = if entry.url.is_some() {
            PhotoStatus::Cached
        } else {
            PhotoStatus::Missing
        };
    }
    map.insert(key.into(), entry);
    save_index(&root, &map).map_err(|e| e.to_string())?;
    asset.product_url = link;
    Ok(())
}

pub fn store(
    key: &str,
    bytes: &[u8],
    source: Option<String>,
    product_url: Option<String>,
    manual: bool,
) -> Result<PhotoAsset, String> {
    let (ext, width, height) = validate(bytes)
        .ok_or("Expected JPEG, PNG or WebP, at least 80 px per side, up to 12 MiB and 40 MP")?;
    let root = dir().map_err(|e| e.to_string())?;
    let name = format!(
        "{}-{}.{ext}",
        slug(key).chars().take(80).collect::<String>(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let asset = PhotoAsset {
        status: PhotoStatus::Cached,
        url: Some(format!("{PREFIX}{name}")),
        manual,
        product_url,
        webview_url: Some(format!("http://rig-photo.localhost/{name}")),
        crop: match source.as_deref() {
            Some("https://dlcdnwebimgs.asus.com/gain/2AE4F74D-8055-4752-B7CC-CABB53467CDC") => {
                Some(SlotRect {
                    x: 8.,
                    y: 4.75,
                    w: 84.,
                    h: 90.5,
                })
            }
            Some("https://dlcdnwebimgs.asus.com/gain/83C04726-B200-4BC9-BE9C-9492904B52B4") => {
                Some(SlotRect {
                    x: 4.,
                    y: 36.,
                    w: 92.,
                    h: 28.,
                })
            }
            _ => None,
        },
        source_url: source,
        width,
        height,
    };
    let mut map = index();
    let old = map.insert(key.into(), asset.clone());
    let save = || -> io::Result<()> {
        fs::create_dir_all(&root)?;
        fs::write(root.join(&name), bytes)?;
        save_index(&root, &map)
    };
    if let Err(e) = save() {
        let _ = fs::remove_file(root.join(name));
        return Err(e.to_string());
    }
    if let Some(previous) = old.as_ref().and_then(file_of).filter(|p| *p != name) {
        let _ = fs::remove_file(root.join(previous));
    }
    Ok(asset)
}
pub fn clear() -> io::Result<()> {
    let root = dir()?;
    for entry in index().values().filter_map(file_of).chain(["index.json"]) {
        match fs::remove_file(root.join(entry)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => (),
        }
    }
    Ok(())
}

pub enum Submitted {
    Photo {
        bytes: Vec<u8>,
        source: String,
        page: Option<String>,
    },
    LinkOnly(String),
}

fn valid_download(bytes: &[u8]) -> bool {
    validate(bytes).is_some_and(|(_, w, h)| w >= 120 && h >= 120)
}

pub async fn submitted(client: &Client, url: Url, rear: bool) -> Result<Submitted, String> {
    let (target, bytes) = match fetch(client, &url, Access::User).await {
        Ok(response) => response,
        Err(FetchError::Blocked) => return Ok(Submitted::LinkOnly(url.into())),
        Err(FetchError::Failed(message)) => return Err(message.into()),
    };
    if valid_download(&bytes) {
        return Ok(Submitted::Photo {
            bytes,
            source: url.into(),
            page: None,
        });
    }
    const INVALID: &str = "Use a JPEG, PNG or WebP at least 120 px per side, up to 12 MiB and 40 MP, or an HTML product page.";
    let html = std::str::from_utf8(&bytes)
        .ok()
        .filter(|s| s.contains('<') && s.contains('>'))
        .ok_or(INVALID)?;
    if !blocked(html) {
        for candidate in extract_images_from_html(&target, html, rear).iter().take(6) {
            if let Ok((_, bytes)) = fetch(client, candidate, Access::User).await
                && valid_download(&bytes)
            {
                return Ok(Submitted::Photo {
                    bytes,
                    source: candidate.to_string(),
                    page: Some(url.into()),
                });
            }
        }
    }
    Ok(Submitted::LinkOnly(url.into()))
}

pub async fn lookup_missing(snapshot: &mut RigSnapshot, keys: Vec<String>) -> io::Result<()> {
    let client = client().ok_or_else(|| io::Error::other("HTTPS unavailable"))?;
    let mut jobs = tokio::task::JoinSet::new();
    let mut pending = keys.into_iter();
    loop {
        while jobs.len() < 3
            && let Some(key) = pending.next()
        {
            if is_non_physical(&key) {
                continue;
            }
            let asset = snapshot
                .photos
                .get(&key)
                .ok_or_else(|| io::Error::other("Unknown photo key"))?;
            if asset.status != PhotoStatus::Missing {
                continue;
            }
            let client = client.clone();
            jobs.spawn(async move {
                let found = lookup(&client, &key).await;
                (key, found)
            });
        }
        let Some(result) = jobs.join_next().await else {
            break;
        };
        let (key, found) = result?;
        if let Some((bytes, source, page)) = found
            && let Some(asset) = snapshot.photos.get_mut(&key)
        {
            *asset = store(
                &key,
                &bytes,
                Some(source),
                asset.product_url.clone().or(page),
                false,
            )
            .map_err(io::Error::other)?;
        }
    }
    Ok(())
}
