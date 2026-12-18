use reqwest::{
    Client, Url,
    dns::{Addrs, Name, Resolve, Resolving},
};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

const INVALID: &str = "Use a public HTTPS URL without a username, password or custom port.";
const TIMEOUT: Duration = Duration::from_secs(8);

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_multicast()
                && !v.is_documentation()
                && !matches!(
                    v.octets(),
                    [0 | 240.., ..]
                        | [100, 64..=127, ..]
                        | [198, 18..=19, ..]
                        | [192, 0, 0, _]
                        | [192, 88, 99, _]
                )
        }
        IpAddr::V6(v) => {
            matches!(v.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    v.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}

fn valid_url(url: &Url) -> bool {
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    if let Some(domain) = url.domain() {
        let name = domain.trim_end_matches('.');
        return name.contains('.')
            && !matches!(
                name.rsplit('.').next(),
                Some("localhost" | "local" | "internal" | "lan" | "home" | "arpa")
            );
    }
    url.host_str()
        .and_then(|host| host.trim_matches(['[', ']']).parse().ok())
        .is_some_and(public)
}

async fn addresses(domain: &str) -> io::Result<Vec<SocketAddr>> {
    let addresses = tokio::net::lookup_host((domain, 443))
        .await?
        .collect::<Vec<_>>();
    if addresses.is_empty() || addresses.iter().any(|a| !public(a.ip())) {
        return Err(io::Error::other(INVALID));
    }
    Ok(addresses)
}

pub async fn validate_public_https_url(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    let url = Url::parse(raw).map_err(|_| INVALID)?;
    if !raw
        .get(..8)
        .is_some_and(|s| s.eq_ignore_ascii_case("https://"))
        || raw.chars().any(|c| c.is_control() || c == char::from(92))
        || raw[8..]
            .split(['/', '?', '#'])
            .next()
            .is_none_or(|a| a.is_empty() || a.contains('@'))
        || !valid_url(&url)
    {
        return Err(INVALID.into());
    }
    if let Some(domain) = url.domain() {
        tokio::time::timeout(TIMEOUT, addresses(domain))
            .await
            .map_err(|_| "The website address took too long to resolve.")?
            .map_err(|_| "The website must resolve to a public address.")?;
    }
    Ok(url)
}

struct PublicDns;

impl Resolve for PublicDns {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let resolved = addresses(name.as_str()).await?;
            Ok(Box::new(resolved.into_iter()) as Addrs)
        })
    }
}

pub fn client() -> Option<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .dns_resolver(Arc::new(PublicDns))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36")
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .build().ok()
}

fn listed(url: &Url, hosts: &[&str]) -> bool {
    url.domain().is_some_and(|domain| {
        hosts
            .iter()
            .any(|h| domain == *h || domain.strip_suffix(h).is_some_and(|p| p.ends_with('.')))
    })
}

pub(super) fn trusted_page(url: &Url) -> bool {
    valid_url(url)
        && listed(
            url,
            &[
                "asus.com",
                "amd.com",
                "corsair.com",
                "techpowerup.com",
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
                "bhphotovideo.com",
                "anandtech.com",
                "tomshardware.com",
                "yubico.com",
                "cyberpowersystems.com",
                "veikk.com",
                "rtings.com",
                "bestbuy.com",
                "bhphoto.com",
                "microcenter.com",
                "storagereview.com",
                "guru3d.com",
                "kitguru.net",
                "tweaktown.com",
                "pcgamer.com",
                "steelseries.com",
                "keychron.com",
                "bowerswilkins.com",
                "sony.com",
                "lg.com",
                "benq.com",
                "acer.com",
                "hp.com",
                "lenovo.com",
                "noctua.at",
                "bequiet.com",
                "fractal-design.com",
                "seasonic.com",
                "zotac.com",
                "pny.com",
                "sabrent.com",
                "solidigm.com",
                "kioxia.com",
                "teamgroupinc.com",
                "adata.com",
                "lexar.com",
                "wacom.com",
                "huion.com",
                "xp-pen.com",
                "newegg.com",
                "logitechg.com",
                "razerzone.com",
                "alienware.com",
                "samsungssd.com",
                "shure.com",
                "rode.com",
                "hyperx.com",
                "arctic.de",
            ],
        )
}

pub(super) fn trusted(url: &Url) -> bool {
    trusted_page(url)
        || valid_url(url)
            && listed(
                url,
                &[
                    "tpucdn.com",
                    "wikimedia.org",
                    "wikipedia.org",
                    "duckduckgo.com",
                    "datocms-assets.com",
                    "cloudinary.com",
                    "ctfassets.net",
                    "m.media-amazon.com",
                    "neweggimages.com",
                    "bbystatic.com",
                    "sitecorecloud.io",
                    "shopify.com",
                    "cloudfront.net",
                    "akamaized.net",
                    "fastly.net",
                    "wp.com",
                    "bing.com",
                    "bing.net",
                    "ssl-images-amazon.com",
                    "dellcdn.com",
                ],
            )
}

#[derive(Clone, Copy)]
pub(super) enum Access {
    Automatic,
    User,
}

pub(super) enum FetchError {
    Blocked,
    Failed(&'static str),
}

pub(super) async fn fetch(
    client: &Client,
    url: &Url,
    access: Access,
) -> Result<(Url, Vec<u8>), FetchError> {
    use FetchError::{Blocked, Failed};
    const SIZE: FetchError = Failed("This download exceeds 12 MiB.");
    let mut target = url.clone();
    for _ in 0..=4 {
        if !valid_url(&target) || matches!(access, Access::Automatic) && !trusted(&target) {
            return Err(Failed(INVALID));
        }
        let mut response = client
            .get(target.clone())
            .send()
            .await
            .map_err(|_| Failed("Could not download the HTTPS link."))?;
        if response.remote_addr().is_some_and(|a| !public(a.ip())) {
            return Err(Failed(INVALID));
        }
        if response.status().is_redirection() {
            target = response
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|h| h.to_str().ok())
                .and_then(|v| target.join(v).ok())
                .ok_or(Failed(INVALID))?;
            continue;
        }
        if matches!(response.status().as_u16(), 401 | 403 | 429 | 503) {
            return Err(Blocked);
        }
        if !response.status().is_success() {
            return Err(Failed(
                "The website did not return a photo or product page.",
            ));
        }
        if response
            .content_length()
            .is_some_and(|n| n > super::MAX as u64)
        {
            return Err(SIZE);
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| Failed("The download was interrupted."))?
        {
            if chunk.len() > super::MAX - bytes.len() {
                return Err(SIZE);
            }
            bytes.extend_from_slice(&chunk);
        }
        return Ok((target, bytes));
    }
    Err(Failed("The website redirected too many times."))
}
