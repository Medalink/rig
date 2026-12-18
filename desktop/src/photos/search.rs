use super::{
    catalog,
    html::{attr, blocked, decode, extract_images_from_html, plausible},
    validate,
    web::{Access, fetch, trusted, trusted_page},
};
use crate::model::slug;
use reqwest::{Client, Url};
use serde_json::Value;

pub(super) type Hit = (Vec<u8>, String, Option<String>);

fn matches_model(query: &str, title: &str, link: &str) -> bool {
    let model = slug(query);
    let text = slug(&format!("{title} {link}"));
    let compact = text.replace('-', "");
    if text.contains("-vs-") || text.contains("-compare-") {
        return false;
    }
    if text.split('-').any(|word| {
        let version = word.strip_prefix('v').is_some_and(|n| {
            !n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit())
        });
        let variant = matches!(
            word,
            "tkl" | "tenkeyless" | "analog" | "hyperspeed" | "ultra" | "infinity" | "inf"
        );
        (version || variant) && !model.split('-').any(|t| t == word)
    }) {
        return false;
    }
    let mut terms = model.split('-').filter(|w| {
        !matches!(
            *w,
            "portable"
                | "monitor"
                | "processor"
                | "tm"
                | "inc"
                | "rear"
                | "io"
                | "computer"
                | "gb"
                | "ssd"
                | "ram"
                | "usb"
        )
    });
    terms.clone().next().is_some()
        && terms.all(|w| {
            if w.len() == 1 {
                text.split('-').any(|t| t == w)
            } else {
                compact.contains(w)
            }
        })
}

async fn image(client: &Client, url: &Url, page: Option<Url>) -> Option<Hit> {
    let (source, bytes) = fetch(client, url, Access::Automatic).await.ok()?;
    let (_, width, height) = validate(&bytes)?;
    (width >= 150 && height >= 120 && width <= height * 6 && height <= width * 6)
        .then(|| (bytes, source.to_string(), page.map(Into::into)))
}

async fn product(client: &Client, page: &Url, query: &str, rear: bool) -> Option<Hit> {
    let (target, bytes) = fetch(client, page, Access::Automatic).await.ok()?;
    let html = std::str::from_utf8(&bytes).ok()?;
    if !trusted_page(&target) || blocked(html) {
        return None;
    }
    let title = html
        .split_once("<title")
        .and_then(|(_, v)| v.split_once('>'))
        .and_then(|(_, v)| v.split_once('<'))
        .map_or("", |(v, _)| v);
    if target.path().trim_end_matches('/') != page.path().trim_end_matches('/')
        && !matches_model(query, title, target.as_str())
    {
        return None;
    }
    for url in extract_images_from_html(&target, html, rear)
        .iter()
        .filter(|u| trusted(u))
        .take(6)
    {
        if let Some(hit) = image(client, url, Some(target.clone())).await {
            return Some(hit);
        }
    }
    None
}

async fn bing(client: &Client, query: &str) -> Option<Hit> {
    let mut url = Url::parse("https://www.bing.com/images/search").ok()?;
    url.query_pairs_mut()
        .extend_pairs([("q", query), ("form", "HDRSC3")]);
    let (_, bytes) = fetch(client, &url, Access::Automatic).await.ok()?;
    let html = std::str::from_utf8(&bytes).ok()?;
    if blocked(html) {
        return None;
    }
    let mut candidates = Vec::new();
    for tag in html.split('<').filter(|t| t.starts_with("a ")) {
        let Some(record) = attr(tag.split('>').next()?, "m")
            .and_then(|v| serde_json::from_str::<Value>(&decode(v)).ok())
        else {
            continue;
        };
        let Some(src) = record["murl"]
            .as_str()
            .and_then(|v| Url::parse(&decode(v)).ok())
            .filter(|u| trusted(u) && plausible(u))
        else {
            continue;
        };
        let link = record["purl"].as_str().unwrap_or_default();
        let title = record["t"]
            .as_str()
            .or_else(|| record["title"].as_str())
            .unwrap_or_default();
        if !matches_model(query, title, &format!("{link} {src}"))
            || candidates.iter().any(|(u, _)| u == &src)
        {
            continue;
        }
        let page = Url::parse(link).ok().filter(trusted_page);
        candidates.push((src, page));
        if candidates.len() == 16 {
            break;
        }
    }
    candidates.sort_by_key(|(_, page)| page.is_none());
    for (src, page) in candidates.into_iter().take(6) {
        if let Some(hit) = image(client, &src, page).await {
            return Some(hit);
        }
    }
    None
}

async fn duckduckgo(client: &Client, query: &str, rear: bool) -> Option<Hit> {
    let mut url = Url::parse("https://html.duckduckgo.com/html/").ok()?;
    let term = if rear {
        format!("{query} gallery rear IO")
    } else {
        query.to_owned()
    };
    url.query_pairs_mut().append_pair("q", &term);
    let (_, bytes) = fetch(client, &url, Access::Automatic).await.ok()?;
    let html = std::str::from_utf8(&bytes).ok()?;
    if blocked(html) {
        return None;
    }
    let mut pages = Vec::new();
    for item in html.split("<a ").filter(|v| v.contains("result__a")) {
        let Some((tag, body)) = item.split_once('>') else {
            continue;
        };
        let Some(link) = attr(tag, "href").and_then(|v| url.join(&decode(v)).ok()) else {
            continue;
        };
        let target = link
            .query_pairs()
            .find(|(k, _)| k == "uddg")
            .and_then(|(_, v)| Url::parse(&v).ok())
            .unwrap_or(link);
        let title = body
            .split("</a>")
            .next()
            .unwrap_or_default()
            .replace("<b>", "")
            .replace("</b>", "");
        if trusted_page(&target)
            && matches_model(query, &title, target.as_str())
            && !pages.contains(&target)
        {
            pages.push(target);
        }
    }
    for page in pages.iter().take(4) {
        if let Some(hit) = product(client, page, query, rear).await {
            return Some(hit);
        }
    }
    None
}

async fn commons(client: &Client, query: &str) -> Option<Hit> {
    let mut url = Url::parse("https://commons.wikimedia.org/w/api.php").ok()?;
    url.query_pairs_mut().extend_pairs([
        ("action", "query"),
        ("generator", "search"),
        ("gsrnamespace", "6"),
        ("gsrsearch", query),
        ("gsrlimit", "5"),
        ("prop", "imageinfo"),
        ("iiprop", "url|mime"),
        ("iiurlwidth", "1200"),
        ("format", "json"),
    ]);
    let (_, bytes) = fetch(client, &url, Access::Automatic).await.ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    for page in value["query"]["pages"].as_object()?.values() {
        let info = &page["imageinfo"][0];
        if matches!(
            info["mime"].as_str(),
            Some("image/jpeg" | "image/png" | "image/webp")
        ) && matches_model(query, page["title"].as_str().unwrap_or_default(), "")
            && let Some(src) = info["thumburl"].as_str()
            && let Ok(url) = Url::parse(src)
            && let Some(hit) = image(client, &url, None).await
        {
            return Some(hit);
        }
    }
    None
}

async fn wikipedia(client: &Client, query: &str) -> Option<Hit> {
    let mut url = Url::parse("https://en.wikipedia.org/api/rest_v1/page/summary/").ok()?;
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .push(&query.replace(' ', "_"));
    let (_, bytes) = fetch(client, &url, Access::Automatic).await.ok()?;
    let value: Value = serde_json::from_slice(&bytes).ok()?;
    if !matches_model(query, value["title"].as_str()?, "") {
        return None;
    }
    for key in ["originalimage", "thumbnail"] {
        if let Some(src) = value[key]["source"].as_str()
            && let Ok(url) = Url::parse(src)
            && plausible(&url)
            && let Some(hit) = image(client, &url, None).await
        {
            return Some(hit);
        }
    }
    None
}

pub async fn lookup(client: &Client, key: &str) -> Option<Hit> {
    if catalog::is_non_physical(key) {
        return None;
    }
    let rear = key.ends_with("-rear-io");
    let key = catalog::clean(key);
    let query = catalog::query(key);
    let page = catalog::page(key);
    if !rear
        && let Some(url) = catalog::studio(key)
        && let Some(hit) = image(client, &url, page.clone()).await
    {
        return Some(hit);
    }
    if let Some(page) = page
        && let Some(hit) = product(client, &page, &query, rear).await
    {
        return Some(hit);
    }
    if !rear && let Some(hit) = bing(client, &query).await {
        return Some(hit);
    }
    if let Some(hit) = duckduckgo(client, &query, rear).await {
        return Some(hit);
    }
    if rear {
        return None;
    }
    if let Some(hit) = commons(client, &query).await {
        return Some(hit);
    }
    wikipedia(client, &query).await
}
