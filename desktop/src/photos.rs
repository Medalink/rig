use crate::{
    layouts::local_root,
    model::{PhotoAsset, PhotoStatus, RigSnapshot, SlotRect, slug},
};
use fleet_media::Image;
use reqwest::{Client, Url};
use std::{
    collections::HashMap,
    fs,
    io::{self, Read},
    path::PathBuf,
    time::Duration,
};
use tauri::http::{Response, header};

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
    for key in keys.filter(|k| !k.is_empty()) {
        s.photos.entry(key.clone()).or_insert_with(|| {
            cached
                .remove(key)
                .filter(|v| file_of(v).and_then(read_photo).is_some())
                .unwrap_or_default()
        });
    }
}
pub fn store(key: &str, bytes: &[u8], source: Option<String>) -> Result<PhotoAsset, String> {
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
        manual: source.is_none(),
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
        fs::write(root.join("index.tmp"), serde_json::to_vec(&map)?)?;
        fs::rename(root.join("index.tmp"), root.join("index.json"))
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

fn trusted(url: &Url) -> bool {
    const HOSTS: &[&str] = &[
        "asus.com",
        "amd.com",
        "corsair.com",
        "techpowerup.com",
        "tpucdn.com",
        "wikimedia.org",
        "duckduckgo.com",
        "gskill.com",
        "seagate.com",
        "skhynix.com",
        "dell.com",
        "intel.com",
        "nvidia.com",
        "samsung.com",
        "msi.com",
        "gigabyte.com",
        "asrock.com",
        "kingston.com",
        "crucial.com",
        "wd.com",
        "westerndigital.com",
        "lian-li.com",
        "razer.com",
        "logitech.com",
        "logi.com",
        "nzxt.com",
        "coolermaster.com",
        "elgato.com",
        "sandisk.com",
        "sapphiretech.com",
        "datocms-assets.com",
        "cloudinary.com",
        "ctfassets.net",
        "m.media-amazon.com",
        "neweggimages.com",
        "bhphotovideo.com",
        "anandtech.com",
        "tomshardware.com",
    ];
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.domain().is_some_and(|host| {
            HOSTS
                .iter()
                .any(|h| host == *h || host.strip_suffix(h).is_some_and(|p| p.ends_with('.')))
        })
}
pub fn client() -> Option<Client> {
    Client::builder()
        .https_only(true)
        .user_agent("Rig/0.1 (Windows hardware photo lookup)")
        .timeout(Duration::from_secs(7))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 4 && trusted(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .ok()
}
async fn fetch(client: &Client, url: &Url, limit: usize) -> Option<Vec<u8>> {
    if !trusted(url) {
        return None;
    }
    let mut response = client.get(url.clone()).send().await.ok()?;
    if !response.status().is_success()
        || response.content_length().is_some_and(|n| n > limit as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > limit - bytes.len() {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    Some(bytes)
}
async fn image(client: &Client, url: &Url) -> Option<(Vec<u8>, String)> {
    let bytes = fetch(client, url, MAX).await?;
    validate(&bytes)?;
    Some((bytes, url.to_string()))
}
fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let value = tag.split_once(&format!("{key}="))?.1;
    let quote = value.chars().next()?;
    if ![char::from(34), char::from(39)].contains(&quote) {
        return None;
    }
    value.get(1..)?.split_once(quote).map(|v| v.0)
}
async fn product(client: &Client, page: &Url, rear: bool) -> Option<(Vec<u8>, String)> {
    let html = String::from_utf8(fetch(client, page, 5 * 1024 * 1024).await?).ok()?;
    let mut candidates = Vec::new();
    for tag in html
        .split('<')
        .map(|v| v.split('>').next().unwrap_or_default())
    {
        let url =
            if tag.starts_with("img ") && page.domain().is_some_and(|d| d.ends_with("asus.com")) {
                let alt = attr(tag, "alt").unwrap_or_default().to_ascii_lowercase();
                let wrong_angle = if rear {
                    !alt.contains("rear i/o") && !alt.contains("rear io")
                } else {
                    !alt.contains("front view")
                        && !alt.contains("2d+lighting")
                        && !alt.contains("top view")
                };
                if wrong_angle
                    || alt.contains("box")
                    || alt.contains("angled")
                    || alt.contains("accessories")
                {
                    continue;
                }
                attr(tag, "src")
                    .and_then(|src| src.split_once("/gain/"))
                    .and_then(|(_, tail)| tail.split('/').next())
                    .map(|id| format!("https://dlcdnwebimgs.asus.com/gain/{id}"))
            } else if !rear && tag.starts_with("meta ") && tag.contains("og:image") {
                attr(tag, "content").map(|s| s.replace("c_scale%2Cq_auto%2Cw_96/", "w_1200/"))
            } else {
                None
            };
        if let Some(src) = url
            && let Ok(candidate) = page.join(&src.replace("&amp;", "&"))
            && !candidate.path().to_ascii_lowercase().contains("logo")
            && !candidates.contains(&candidate)
        {
            if tag.starts_with("img ") {
                candidates.insert(0, candidate)
            } else {
                candidates.push(candidate)
            }
        }
    }
    for url in candidates.iter().take(3) {
        if let Some(hit) = image(client, url).await {
            return Some(hit);
        }
    }
    None
}

fn catalog(key: &str) -> Option<Url> {
    let model = key
        .trim_start_matches("asustek-computer-inc-")
        .trim_start_matches("asus-")
        .trim_end_matches("-rear-io");
    let url = if model.starts_with("rog-astral-lc-geforce-rtx-5090-32gb-oc") {
        "https://rog.asus.com/graphics-cards/graphics-cards/rog-astral/rog-astral-lc-rtx5090-o32g-gaming/gallery/".into()
    } else if let Some(family) = ["rog-crosshair", "rog-maximus", "rog-strix", "rog-zenith"]
        .iter()
        .find(|f| model.starts_with(**f))
    {
        format!("https://rog.asus.com/motherboards/{family}/{model}/gallery/")
    } else if model.starts_with("tuf-gaming-") || model.starts_with("prime-") {
        let family = if model.starts_with("prime-") {
            "prime"
        } else {
            "tuf-gaming"
        };
        format!(
            "https://www.asus.com/motherboards-components/motherboards/{family}/{model}/gallery/"
        )
    } else {
        let ryzen = model.strip_prefix("amd-ryzen-")?;
        let chip = ryzen.split('-').nth(1)?;
        let series = chip.chars().next()?.to_digit(10)?;
        let part = ryzen.split('-').take(2).collect::<Vec<_>>().join("-");
        format!(
            "https://www.amd.com/en/products/processors/desktops/ryzen/{series}000-series/amd-ryzen-{part}.html"
        )
    };
    Url::parse(&url).ok()
}
async fn commons(client: &Client, query: &str) -> Option<(Vec<u8>, String)> {
    let mut url = Url::parse("https://commons.wikimedia.org/w/api.php").ok()?;
    url.query_pairs_mut().extend_pairs([
        ("action", "query"),
        ("generator", "search"),
        ("gsrnamespace", "6"),
        ("gsrsearch", query),
        ("gsrlimit", "3"),
        ("prop", "imageinfo"),
        ("iiprop", "url|mime"),
        ("iiurlwidth", "1200"),
        ("format", "json"),
    ]);
    let value: serde_json::Value =
        serde_json::from_slice(&fetch(client, &url, 512 * 1024).await?).ok()?;
    for page in value["query"]["pages"].as_object()?.values() {
        let info = &page["imageinfo"][0];
        let title = slug(page["title"].as_str().unwrap_or_default());
        if matches!(
            info["mime"].as_str(),
            Some("image/jpeg" | "image/png" | "image/webp")
        ) && query
            .split_whitespace()
            .filter(|p| p.len() >= 3)
            .all(|p| title.contains(p))
            && let Some(src) = info["thumburl"].as_str()
            && let Ok(url) = Url::parse(src)
            && let Some(hit) = image(client, &url).await
        {
            return Some(hit);
        }
    }
    None
}
async fn search(client: &Client, query: &str, rear: bool) -> Option<(Vec<u8>, String)> {
    let mut url = Url::parse("https://html.duckduckgo.com/html/").ok()?;
    url.query_pairs_mut().append_pair("q", query);
    let html = String::from_utf8(fetch(client, &url, 2 * 1024 * 1024).await?).ok()?;
    let mut pages = Vec::new();
    let identifying_terms = query
        .split_whitespace()
        .filter(|t| t.len() >= 4 && t.bytes().any(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>();
    for tag in html.split("<a ").filter(|v| v.contains("result__a")) {
        let Some(link) = attr(tag, "href").and_then(|v| url.join(&v.replace("&amp;", "&")).ok())
        else {
            continue;
        };
        let target = link
            .query_pairs()
            .find(|(k, _)| k == "uddg")
            .and_then(|(_, v)| Url::parse(&v).ok())
            .unwrap_or(link);
        let title = tag
            .split_once('>')
            .and_then(|(_, text)| text.split_once("</a>"))
            .map(|(title, _)| title.to_ascii_lowercase())
            .unwrap_or_default();
        if !identifying_terms
            .iter()
            .all(|term| title.contains(term) || target.path().to_ascii_lowercase().contains(term))
        {
            continue;
        }
        if trusted(&target) && !pages.contains(&target) {
            pages.push(target)
        }
    }
    for page in pages.iter().take(4) {
        if let Some(hit) = product(client, page, rear).await {
            return Some(hit);
        }
    }
    None
}
fn studio(key: &str) -> Option<Url> {
    let src = match key {
        "xeneon-edge" => {
            "https://assets.corsair.com/image/upload/w_1200/products/Cases/xeneon-edge/gallery/xeneon_edge_01.png"
        }
        "corsair-force-mp600" => {
            "https://res.cloudinary.com/corsair-pwa/image/upload/w_1200/products/Storage/CSSD-F1000GBMP600/Gallery/MP600_01.png"
        }
        "sk-hynix-platinum-p51-1tb" => {
            "https://www.techpowerup.com/ssd-specs/images/d/1967-front.jpg"
        }
        "sk-hynix-platinum-p51-2tb" => {
            "https://www.techpowerup.com/review/sk-hynix-p51-platinum-2-tb/images/drive1.jpg"
        }
        "sk-hynix-platinum-p41-2tb" => {
            "https://www.techpowerup.com/review/sk-hynix-platinum-p41-2-tb/images/drive1.jpg"
        }
        "seagate-ironwolf-pro-18tb" => {
            "https://www.seagate.com/content/dam/seagate/assets/products/nas-drives/ironwolf-pro-hard-drive/images/ironwolf-pro-hard-drive.png"
        }
        "g-skill-f5-6000j2636h48g" => "https://www.gskill.com/_upload/images/2208301446060.png",
        "dell-aw3423dw" => {
            "https://i.dell.com/is/image/DellContent//content/dam/ss2/product-images/dell-client-products/peripherals/monitors/alienware/aw3423dw/monitor-alienware-aw3423dw-pdp-hero.psd?qlt=95&fit=constrain,1&hei=1200&wid=1600&fmt=jpg"
        }
        k if k.starts_with("lianli-uni-fan-sl-v2") => {
            "https://lian-li.com/wp-content/uploads/2022/11/DSC4843.jpg"
        }
        _ => return None,
    };
    Url::parse(src).ok()
}
pub async fn lookup(client: &Client, key: &str) -> Option<(Vec<u8>, String)> {
    if key.ends_with("-hub")
        || key.starts_with("usb4-root-")
        || matches!(
            key,
            "usb-audio" | "touchscreen" | "hub-controller" | "amd-radeon-tm-graphics"
        )
    {
        return None;
    }
    if let Some(url) = studio(key)
        && let Some(hit) = image(client, &url).await
    {
        return Some(hit);
    }
    let rear = key.ends_with("-rear-io");
    let model = key
        .trim_start_matches("asustek-computer-inc-")
        .replace('-', " ");
    if let Some(url) = catalog(key)
        && let Some(hit) = product(client, &url, rear).await
    {
        return Some(hit);
    }
    let query = if rear
        || model.starts_with("rog ")
        || model.starts_with("tuf ")
        || model.starts_with("prime ")
    {
        format!("site:asus.com {model} gallery")
    } else if model.contains("corsair") || model.contains("xeneon") {
        format!("site:corsair.com {model}")
    } else if model.contains("geforce") || model.contains("radeon") || model.contains("platinum p")
    {
        format!("site:techpowerup.com {model}")
    } else {
        format!("{model} product")
    };
    if let Some(hit) = search(client, &query, rear).await {
        return Some(hit);
    }
    if !rear && let Some(hit) = commons(client, &model).await {
        return Some(hit);
    }
    search(client, &format!("{model} photo"), rear).await
}
