use reqwest::Url;
use serde_json::Value;

pub(super) fn decode(text: &str) -> String {
    text.replace("&quot;", r#"""#)
        .replace("&#34;", r#"""#)
        .replace("&#x22;", r#"""#)
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&#x2F;", "/")
        .replace("&amp;", "&")
}

pub(super) fn attr<'a>(mut tag: &'a str, key: &str) -> Option<&'a str> {
    while !tag.is_empty() {
        tag = tag.trim_start();
        let end = tag.find(|c: char| c == '=' || c.is_ascii_whitespace())?;
        let name = &tag[..end];
        tag = tag[end..].trim_start();
        let Some(value) = tag.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let (content, rest) = match value.chars().next()? {
            quote if quote == '"' || quote == char::from(39) => value[1..].split_once(quote)?,
            _ => value.split_once(char::is_whitespace).unwrap_or((value, "")),
        };
        if name.eq_ignore_ascii_case(key) {
            return Some(content);
        }
        tag = rest;
    }
    None
}

fn images(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for item in items.iter().take(16) {
                images(item, out);
            }
        }
        Value::Object(obj) => {
            if let Some(url) = obj.get("url").or_else(|| obj.get("contentUrl")) {
                images(url, out);
            }
        }
        Value::String(url) if out.len() < 32 => out.push(url.clone()),
        _ => (),
    }
}

fn schema(value: &Value, products: &mut Vec<String>, other: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                schema(item, products, other);
            }
        }
        Value::Object(obj) => {
            let kind = &value["@type"];
            let product = kind == "Product"
                || kind == "ProductGroup"
                || kind
                    .as_array()
                    .is_some_and(|a| a.iter().any(|v| v == "Product"));
            if product {
                images(&value["image"], products);
            } else if kind.is_null() || kind == "WebPage" || kind == "Article" || kind == "Review" {
                images(&value["image"], other);
            }
            for name in [
                "@graph",
                "mainEntity",
                "itemReviewed",
                "hasVariant",
                "itemListElement",
                "item",
            ] {
                if let Some(item) = obj.get(name) {
                    schema(item, products, other);
                }
            }
        }
        _ => (),
    }
}

pub(super) fn plausible(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    url.scheme() == "https"
        && ![
            "logo",
            "favicon",
            "sprite",
            "pixel.gif",
            "/tracking",
            "/icons/",
            "placeholder",
            "no-image",
            "no_image",
            "spacer.",
            "1x1.gif",
            "/badge",
            "/avatar",
            "/flags/",
            "/banners/",
        ]
        .iter()
        .any(|v| path.contains(v))
        && !["svg", "gif", "ico", "avif"].contains(&path.rsplit('.').next().unwrap_or_default())
}

pub(super) fn blocked(html: &str) -> bool {
    let title = html[..html.floor_char_boundary(16384)].to_ascii_lowercase();
    [
        "<title>just a moment",
        "<title>access denied",
        "<title>verifying your connection",
        "<title>robot check",
        "<title>captcha",
        "<title>attention required",
        "<title>are you human",
        "<title>security check",
        "cf-chl-",
        "<title>pardon our interruption",
    ]
    .iter()
    .any(|v| title.contains(v))
}

pub(super) fn extract_images_from_html(page: &Url, html: &str, rear: bool) -> Vec<Url> {
    let asus = page
        .domain()
        .is_some_and(|d| d == "asus.com" || d.ends_with(".asus.com"));
    let mut angles = Vec::new();
    let mut products = Vec::new();
    let mut meta = Vec::new();
    let mut other = Vec::new();
    let mut heroes = Vec::new();
    let mut remaining = html;
    while let Some((_, node)) = remaining.split_once('<') {
        let Some((tag, body)) = node.split_once('>') else {
            break;
        };
        remaining = body;
        let Some(name) = tag.split_ascii_whitespace().next() else {
            continue;
        };
        if name.eq_ignore_ascii_case("img") {
            let Some(src) = attr(tag, "data-src").or_else(|| attr(tag, "src")) else {
                continue;
            };
            let alt = attr(tag, "alt").unwrap_or_default().to_ascii_lowercase();
            if asus && let Some((_, tail)) = src.split_once("/gain/") {
                let wanted = if rear {
                    alt.contains("rear i/o") || alt.contains("rear io")
                } else {
                    alt.contains("front view")
                        || alt.contains("2d+lighting")
                        || alt.contains("top view")
                };
                if wanted
                    && !["box", "angled", "accessories"]
                        .iter()
                        .any(|v| alt.contains(v))
                    && let Some(id) = tail.split(['/', '?']).next()
                    && angles.len() < 12
                {
                    angles.push(format!("https://dlcdnwebimgs.asus.com/gain/{id}"));
                }
            } else if !rear && heroes.len() < 16 {
                let label = format!(
                    "{} {} {alt}",
                    attr(tag, "class").unwrap_or_default(),
                    attr(tag, "id").unwrap_or_default()
                )
                .to_ascii_lowercase();
                if [
                    "hero",
                    "product",
                    "featured",
                    "gallery",
                    "primary",
                    "main-image",
                    "mainimage",
                    "pdp",
                ]
                .iter()
                .any(|v| label.contains(v))
                    || attr(tag, "itemprop") == Some("image")
                    || attr(tag, "fetchpriority") == Some("high")
                {
                    heroes.push(src.to_owned());
                }
            }
        } else if name.eq_ignore_ascii_case("script") {
            let Some(end) = body.match_indices("</").map(|(i, _)| i).find(|i| {
                body.get(*i..*i + 9)
                    .is_some_and(|s| s.eq_ignore_ascii_case("</script>"))
            }) else {
                break;
            };
            remaining = &body[end + 9..];
            if !rear
                && attr(tag, "type").is_some_and(|t| t.eq_ignore_ascii_case("application/ld+json"))
                && let Ok(value) = serde_json::from_str(body[..end].trim())
            {
                schema(&value, &mut products, &mut other);
            }
        } else if !rear && meta.len() < 32 {
            let image = if name.eq_ignore_ascii_case("meta")
                && attr(tag, "property")
                    .or_else(|| attr(tag, "name"))
                    .is_some_and(|key| {
                        matches!(
                            key.to_ascii_lowercase().as_str(),
                            "og:image"
                                | "og:image:url"
                                | "og:image:secure_url"
                                | "twitter:image"
                                | "twitter:image:src"
                        )
                    }) {
                attr(tag, "content")
            } else if name.eq_ignore_ascii_case("link")
                && attr(tag, "rel").is_some_and(|v| v.eq_ignore_ascii_case("image_src"))
            {
                attr(tag, "href")
            } else {
                None
            };
            if let Some(src) = image {
                meta.push(src.to_owned());
            }
        }
    }
    let mut result = Vec::new();
    for src in angles
        .into_iter()
        .chain(products)
        .chain(meta)
        .chain(other)
        .chain(heroes)
    {
        if !src.trim().is_empty()
            && let Ok(url) =
                page.join(&decode(src.trim()).replace("c_scale%2Cq_auto%2Cw_96/", "w_1200/"))
            && plausible(&url)
            && !result.contains(&url)
        {
            result.push(url);
        }
    }
    result
}
