use reqwest::Url;

pub fn is_non_physical(key: &str) -> bool {
    let key = clean(key);
    key.is_empty()
        || key.starts_with("generic-")
        || key.starts_with("usb4-root-")
        || key.starts_with("usb-root-hub")
        || key.starts_with("usb")
            && key.ends_with("-hub")
            && key[3..]
                .trim_end_matches("-hub")
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
        || matches!(
            key,
            "usb5734"
                | "usb2734"
                | "asm107x"
                | "hub-controller"
                | "touchscreen"
                | "usb-audio"
                | "aura-led-controller"
                | "motherboard-lcd-panel"
                | "amd-radeon-tm-graphics"
                | "mediatek-bluetooth"
                | "usb-composite-device"
                | "usb-input-device"
                | "usb-mass-storage-device"
                | "unknown"
                | "unknown-device"
                | "generic"
        )
}

pub(super) fn clean(key: &str) -> &str {
    let key = key
        .trim_start_matches("asustek-computer-inc-")
        .trim_end_matches("-rear-io");
    let key = key.trim_end_matches("-usb-device").trim_end_matches("-usb");
    let key = key.split_once("-rev-").map_or(key, |(base, _)| base);
    if let Some((base, version)) = key.rsplit_once("-v")
        && version.contains('-')
        && version
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        return base;
    }
    if let Some(cpu) = key.strip_suffix("-core-processor")
        && let Some((base, _)) = cpu.rsplit_once('-')
    {
        return base;
    }
    key
}

pub(super) fn query(key: &str) -> String {
    match key {
        "yubikey-otp-fido-ccid" | "yubikey-fido-ccid" => "YubiKey 5".into(),
        "pr1500lcd" => "CyberPower PR1500LCD".into(),
        "vk1060pro" => "VEIKK VK1060PRO".into(),
        "f156p1" => "F156P1 portable monitor".into(),
        "xeneon-edge" => "Corsair Xeneon Edge".into(),
        "lianli-uni-fan-sl" => "Lian Li UNI FAN SL".into(),
        "stream-deck-mini" => "Elgato Stream Deck Mini".into(),
        _ if key.starts_with("stream-deck") => format!("Elgato {}", key.replace('-', " ")),
        _ if key.starts_with("rog-") || key.starts_with("prime-") || key.starts_with("tuf-") => {
            format!("ASUS {}", key.replace('-', " "))
        }
        _ => key
            .replace("lianli-", "Lian Li ")
            .replace("intel-r-", "intel-")
            .replace("-tm-", "-")
            .replace('-', " "),
    }
}

fn vendor(key: &str) -> Option<String> {
    let fixed = match key {
        "xeneon-edge" | "corsair-xeneon-edge" => {
            "https://www.corsair.com/us/en/p/pc-components-accessories/cc-9011306-ww/corsair-xeneon-edge-14-5-inch-lcd-touchscreen-cc-9011306-ww"
        }
        "sk-hynix-platinum-p51-1tb" => {
            "https://www.techpowerup.com/ssd-specs/sk-hynix-platinum-p51-1-tb.d1967"
        }
        "g-skill-f5-6000j2636h48g" => {
            "https://www.gskill.com/product/165/390/1744958080/F5-6000J2636H48GX2-TZ5NR"
        }
        "razer-naga-v2-pro" => "https://www.rtings.com/mouse/reviews/razer/naga-v2-pro",
        "razer-huntsman-v2" => "https://www.rtings.com/keyboard/reviews/razer/huntsman-v2",
        "razer-seiren-x" => "https://www.razer.com/latam-es/streaming-microphones/razer-seiren-x",
        "razer-base-station-chroma" => {
            "https://www.bestbuy.com/site/razer-base-station-chroma-usb-hub-headset-stand-with-a-3-port-usb-3-0-hub-powered-by-chroma-rgb-with-universal-compatibility-black/6367756.p"
        }
        "yubikey-otp-fido-ccid" | "yubikey-fido-ccid" => {
            "https://www.yubico.com/product/yubikey-5-nfc/"
        }
        "vk1060pro" | "veikk-vk1060pro" => {
            "https://www.newegg.com/veikk-vk1060pro-black/p/172-00AX-00088"
        }
        "lianli-uni-fan-sl" => "https://lian-li.com/product/uni-fan-sl/",
        "lianli-uni-fan-sl-v2" => "https://lian-li.com/product/uni-fan-sl-v2/",
        "sk-hynix-platinum-p41-2tb" => {
            "https://www.techpowerup.com/review/sk-hynix-platinum-p41-2-tb/"
        }
        "sk-hynix-platinum-p51-2tb" => {
            "https://www.techpowerup.com/review/sk-hynix-p51-platinum-2-tb/"
        }
        "seagate-ironwolf-pro-18tb" => {
            "https://www.seagate.com/products/nas-drives/ironwolf-pro-hard-drive/"
        }
        "dell-aw3423dw" | "alienware-aw3423dw" => {
            "https://www.rtings.com/monitor/reviews/dell/alienware-aw3423dw"
        }
        "corsair-force-mp600" => {
            "https://www.corsair.com/us/en/p/data-storage/cssd-f1000gbmp600/force-series-gen-4-pcie-nvme-m-2-ssd-cssd-f1000gbmp600"
        }
        "samsung-ssd-990-pro-2tb" | "samsung-ssd-990-pro-1tb" => {
            "https://semiconductor.samsung.com/consumer-storage/internal-ssd/990-pro/"
        }
        "wd-black-sn850x" | "wd-black-sn850x-2000gb" => {
            "https://www.sandisk.com/products/ssd/internal-ssd/wd-black-sn850x-nvme-ssd"
        }
        "intel-core-i9-14900k" | "intel-r-core-tm-i9-14900k" => {
            "https://www.intel.com/content/www/us/en/products/sku/236773/intel-core-i9-processor-14900k-36m-cache-up-to-6-00-ghz/specifications.html"
        }
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.into());
    }
    if let Some(model) = key.strip_prefix("razer-") {
        let category = match model.split('-').next()? {
            "naga" | "viper" | "deathadder" | "basilisk" | "orochi" | "cobra" => "gaming-mice",
            "huntsman" | "blackwidow" | "deathstalker" | "ornata" | "cynosa" => "gaming-keyboards",
            "kiyo" => "streaming-cameras",
            "seiren" => "streaming-microphones",
            "goliathus" | "firefly" | "strider" => "gaming-mouse-mats",
            "kraken" | "blackshark" | "barracuda" => "gaming-headsets",
            _ => "gaming-accessories",
        };
        return Some(format!("https://www.razer.com/{category}/{key}"));
    }
    let model = key.trim_start_matches("elgato-");
    if model.starts_with("stream-deck") || key.starts_with("elgato-") {
        return Some(format!("https://www.elgato.com/us/en/p/{model}"));
    }
    let ups = key.trim_start_matches("cyberpower-");
    if ups.starts_with("pr") && ups.ends_with("lcd") {
        return Some(format!(
            "https://www.cyberpowersystems.com/product/ups/smart-app-sinewave/{ups}/"
        ));
    }
    if key.starts_with("yubikey-") {
        return Some(format!("https://www.yubico.com/product/{key}/"));
    }
    let (brand, part) = key.split_once('-')?;
    Some(match brand {
        "noctua" => format!("https://noctua.at/en/{part}"),
        "lianli" => format!("https://lian-li.com/product/{part}/"),
        "crucial" if part.starts_with("ct") => format!("https://www.crucial.com/ssd/{part}"),
        "msi" => format!(
            "https://www.msi.com/Motherboard/{}",
            part.to_ascii_uppercase()
        ),
        "gigabyte" => format!(
            "https://www.gigabyte.com/Motherboard/{}",
            part.to_ascii_uppercase()
        ),
        "asrock" => format!(
            "https://www.asrock.com/mb/{}/{}/index.asp",
            if part.starts_with(['x', 'a', 'b']) {
                "AMD"
            } else {
                "Intel"
            },
            part.to_ascii_uppercase().replace('-', " ")
        ),
        "logitech" if part.starts_with("mx-") => {
            format!("https://www.logitech.com/en-us/products/mice/{part}.html")
        }
        "logitech" if part.starts_with('g') => {
            format!("https://www.logitechg.com/en-us/products/gaming-mice/{part}.html")
        }
        "steelseries" => format!(
            "https://steelseries.com/gaming-{}/{part}",
            match part.split('-').next()? {
                "arctis" => "headsets",
                "apex" => "keyboards",
                _ => "mice",
            }
        ),
        _ => return None,
    })
}

pub(super) fn page(key: &str) -> Option<Url> {
    let model = key.trim_start_matches("asus-");
    if let Some(url) = vendor(model) {
        return Url::parse(&url).ok();
    }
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

pub(super) fn studio(key: &str) -> Option<Url> {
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
        "g-skill-f5-6000j2636h48g" => "https://www.gskill.com/_upload/images/174495808010.png",
        "dell-aw3423dw" => {
            "https://i.dell.com/is/image/DellContent//content/dam/ss2/product-images/dell-client-products/peripherals/monitors/alienware/aw3423dw/monitor-alienware-aw3423dw-pdp-hero.psd?qlt=95&fit=constrain,1&hei=1200&wid=1600&fmt=jpg"
        }
        "lianli-uni-fan-sl" => {
            "https://lian-li.com/wp-content/uploads/2020/08/Cooling.index_.unifanSL.jpg"
        }
        "lianli-uni-fan-sl-v2" => "https://lian-li.com/wp-content/uploads/2022/11/DSC4843.jpg",
        "razer-base-station-chroma" => {
            "https://pisces.bbystatic.com/image2/BestBuy_US/images/products/6367/6367756cv13d.jpg"
        }
        "vk1060pro" | "veikk-vk1060pro" => {
            "https://c1.neweggimages.com/productimage/nb640/ATVDS210708F0GRQ.jpg"
        }
        "f156p1" => "https://m.media-amazon.com/images/I/71o8PB4XX1L.jpg",
        _ => return None,
    };
    Url::parse(src).ok()
}
