use crate::{
    firmware::{self, Socket},
    model::{
        Bus, Controller, GpuInfo, HardwareAlert, MonitorInfo, Output, RigSnapshot, Severity,
        SlotKind, StorageDrive, UsbControllerGroup, UsbPeripheral, now_ms, slug,
    },
    win32::{self, Device},
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub type Tree<'a> = HashMap<&'a str, &'a Device>;
pub fn ancestors<'a>(d: &'a Device, tree: &'a Tree<'a>) -> impl Iterator<Item = &'a Device> {
    std::iter::successors(Some(d), |v| tree.get(v.parent.as_str()).copied()).take(32)
}

pub fn id_field<'a>(id: &'a str, field: &str, n: usize) -> &'a str {
    id.split_once(field)
        .and_then(|(_, s)| s.get(..n))
        .unwrap_or_default()
}
fn graphics(d: &Device) -> GpuInfo {
    let ven = id_field(&d.id, "VEN_", 4);
    let dev = id_field(&d.id, "DEV_", 4);
    let sub = id_field(&d.id, "SUBSYS_", 8);
    let pci_id = format!("{ven}:{dev}");
    let subsys_id = if sub.len() == 8 {
        format!("{}:{}", &sub[4..], &sub[..4])
    } else {
        String::new()
    };
    let display_name = match (pci_id.as_str(), subsys_id.as_str()) {
        ("10DE:2B85", "1043:89EC") => "ASUS ROG Astral LC GeForce RTX 5090 32GB OC".into(),
        _ => d.name.clone(),
    };
    let vendor_name = match ven {
        "10DE" => "NVIDIA",
        "1002" => "AMD",
        "8086" => "Intel",
        _ => "",
    }
    .into();
    let is_integrated = ven == "8086" && !d.name.contains("Arc")
        || ven == "1002"
            && (dev == "13C0"
                || d.name.contains("Radeon(TM) Graphics")
                || d.name.contains("Radeon Graphics"));
    let (memory, vbios) = win32::gpu_details(d);
    let vram_bytes = if ven == "10DE" && dev == "2B85" {
        Some(32u64 << 30)
    } else {
        memory
    };
    GpuInfo {
        slot_id: None,
        name: d.name.clone(),
        vendor_name,
        photo_key: slug(&display_name),
        display_name,
        pci_bus: d.bus,
        pci_id,
        subsys_id,
        vram_bytes,
        driver_version: d.driver.clone(),
        vbios,
        link_gen_current: d.speed,
        link_gen_max: d.max_speed,
        link_width_current: d.width,
        link_width_max: d.max_width,
        is_integrated,
    }
}
pub async fn nvidia(query: &str) -> Option<String> {
    let path = std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .filter(|d| d.is_absolute())
            .map(|p| p.join("nvidia-smi.exe"))
            .find(|p| p.exists())
    })?;
    let mut command = tokio::process::Command::new(path);
    command
        .creation_flags(0x08000000)
        .kill_on_drop(true)
        .arg(format!("--query-gpu={query}"))
        .arg("--format=csv,noheader,nounits");
    let out = tokio::time::timeout(Duration::from_millis(2500), command.output())
        .await
        .ok()?
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
async fn enrich(gpus: &mut [GpuInfo]) {
    if !gpus.iter().any(|g| g.vendor_name == "NVIDIA") {
        return;
    }
    let Some(out) = nvidia("pci.bus_id,memory.total,driver_version,vbios_version,pcie.link.gen.current,pcie.link.gen.max,pcie.link.width.current,pcie.link.width.max").await else {
        return;
    };
    for line in out.lines() {
        let fields = line.split(',').map(str::trim).collect::<Vec<_>>();
        let [id, mem, driver, vbios, speed, max_speed, width, max_width] = fields.as_slice() else {
            continue;
        };
        let Some(bus) = id
            .split(':')
            .nth(1)
            .and_then(|v| u32::from_str_radix(v, 16).ok())
        else {
            continue;
        };
        let Some(g) = gpus
            .iter_mut()
            .find(|g| g.vendor_name == "NVIDIA" && g.pci_bus == Some(bus))
        else {
            continue;
        };
        g.driver_version = (*driver).into();
        g.vbios = (*vbios).into();
        g.vram_bytes = g
            .vram_bytes
            .or_else(|| mem.parse::<u64>().ok().map(|v| v << 20));
        g.link_gen_current = speed.parse().ok().or(g.link_gen_current);
        g.link_gen_max = max_speed.parse().ok().or(g.link_gen_max);
        g.link_width_current = width.parse().ok().or(g.link_width_current);
        g.link_width_max = max_width.parse().ok().or(g.link_width_max);
    }
}
fn socket_for<'a>(
    sockets: &'a [Socket],
    controller: &Device,
    tree: &Tree<'_>,
    kinds: &[SlotKind],
) -> Option<&'a Socket> {
    for node in ancestors(controller, tree).filter(|n| n.id.starts_with("PCI")) {
        let mut matches = sockets
            .iter()
            .filter(|s| {
                kinds.contains(&s.kind)
                    && s.bus.is_some()
                    && s.bus == node.bus
                    && (s.bus != Some(0) || s.address.is_some() && s.address == node.address)
            })
            .peekable();
        if let Some(first) = matches.next() {
            if matches.peek().is_none() {
                return Some(first);
            }
            return std::iter::once(first)
                .chain(matches)
                .find(|s| s.address.is_some() && s.address == node.address);
        }
    }
    None
}
fn describe_disk(d: &mut StorageDrive) {
    let model = d.model.trim();
    let (vendor, name) = match model {
        "SHPP51-1000GM" => ("SK hynix", "Platinum P51 1TB"),
        "SHPP51-2000GM" => ("SK hynix", "Platinum P51 2TB"),
        "SHPP41-2000GM" => ("SK hynix", "Platinum P41 2TB"),
        m if m.starts_with("ST18000NE000") => ("Seagate", "IronWolf Pro 18TB"),
        m if m.starts_with("Force MP600") => ("Corsair", m),
        m if m.starts_with("ST") => ("Seagate", m),
        m if m.starts_with("WD") => ("Western Digital", m),
        m if m.starts_with("SHPP") => ("SK hynix", m),
        m => ("", m),
    };
    d.brand = if vendor.is_empty() {
        name.split_whitespace().next().unwrap_or_default()
    } else {
        vendor
    }
    .into();
    d.friendly_name = format!("{vendor} {name}").trim().to_owned();
    d.photo_key = slug(&d.friendly_name);
    for part in &mut d.partitions {
        part.kind = match part.type_guid.as_str() {
            "c12a7328-f81f-11d2-ba4b-00a0c93ec93b" => "EFI System",
            "ebd0a0a2-b9e5-4433-87c0-68b6b72699c7" => "Windows Basic Data",
            "de94bba4-06d1-4d40-a16a-bfd50179d6ac" => "Windows Recovery",
            "e3c9e316-0b5c-4db8-817d-f92df00215ae" => "Microsoft Reserved",
            "4f68bce3-e8cd-4db1-96e7-fbcaf984b709" => "Linux x86-64 root (/)",
            "0fc63daf-8483-4772-8e79-3d69d8477de4" => "Linux Filesystem Data",
            "0657fd6d-a4ab-43c4-84e5-0933c84b4f4f" => "Linux Swap",
            "" => "MBR",
            _ => "Other GPT",
        }
        .into();
    }
}
fn monitor(
    d: &Device,
    parent: Option<&GpuInfo>,
    mut output: Output,
    verified: bool,
) -> MonitorInfo {
    let path = [
        "SYSTEM",
        "CurrentControlSet",
        "Enum",
        &d.id,
        "Device Parameters",
    ]
    .join(&char::from(92).to_string());
    let edid = win32::registry(&path, "EDID");
    let manufacturer = edid
        .get(8..10)
        .map(|b| {
            let id = u16::from_be_bytes([b[0], b[1]]);
            [10, 5, 0]
                .iter()
                .map(|shift| char::from(64 + ((id >> shift) & 31) as u8))
                .collect::<String>()
        })
        .unwrap_or_default();
    let descriptor = |tag| {
        edid.get(54..126)?
            .as_chunks::<18>()
            .0
            .iter()
            .find(|b| b[0] == 0 && b[1] == 0 && b[3] == tag)
            .map(|b| {
                String::from_utf8_lossy(&b[5..])
                    .trim_matches(|c: char| c.is_whitespace() || c == char::from(0))
                    .to_owned()
            })
            .filter(|s| !s.is_empty())
    };
    let model = descriptor(0xfc).unwrap_or_else(|| d.name.clone());
    let serial = descriptor(0xff)
        .or_else(|| {
            edid.get(12..16)?
                .try_into()
                .ok()
                .map(u32::from_le_bytes)
                .filter(|n| *n != 0)
                .map(|n| n.to_string())
        })
        .unwrap_or_default();
    let is_igpu = parent.is_some_and(|g| g.is_integrated);
    if verified && is_igpu && output == Output::DisplayPort {
        output = Output::UsbC
    }
    MonitorInfo {
        instance_id: d.id.clone(),
        manufacturer,
        photo_key: slug(&model),
        model,
        serial,
        output_tech: output,
        parent_gpu: parent.map(|g| g.display_name.clone()).unwrap_or_default(),
        is_igpu,
    }
}

fn usb(devices: &[Device], tree: &Tree<'_>) -> Vec<UsbControllerGroup> {
    let mut groups: Vec<UsbControllerGroup> = Vec::new();
    for d in devices.iter().filter(|d| {
        d.id.starts_with("USB")
            && !d.id.contains("&MI_")
            && !d.id.contains("ROOT_HUB")
            && !d.name.contains("Virtual power coordination")
    }) {
        let host = ancestors(d, tree).find(|n| n.id.starts_with("PCI"));
        let controller = host.map(|n| n.name.as_str()).unwrap_or_default();
        let name = match d.id.get(4..21) {
            Some("VID_0489&PID_E13A") => "MediaTek Bluetooth",
            _ => d.name.as_str(),
        };
        let lower = name.to_ascii_lowercase();
        let (kind, group) = if crate::cooling::internal_controller(d)
            || ["aura", "motherboard lcd", "bluetooth", "usb audio"]
                .iter()
                .any(|v| lower.contains(v))
        {
            (Controller::Internal, "Internal motherboard headers")
        } else if d.id.starts_with("USB4")
            || host.is_some_and(|h| h.id.contains("VEN_1B21&DEV_2426"))
            || controller.contains("USB4")
            || controller.contains("Thunderbolt")
            || lower.contains("xeneon")
        {
            (Controller::Usb4, "USB4 / Thunderbolt")
        } else if host
            .is_some_and(|h| h.path.matches("PCI(").count() <= 2 && !h.id.contains("DEV_43"))
        {
            (Controller::Cpu, "CPU-direct USB")
        } else {
            (Controller::Chipset, "Chipset USB")
        };
        let i = groups
            .iter()
            .position(|g| g.kind == kind)
            .unwrap_or_else(|| {
                groups.push(UsbControllerGroup {
                    name: group.into(),
                    kind,
                    devices: Vec::new(),
                });
                groups.len() - 1
            });
        groups[i].devices.push(UsbPeripheral {
            header_slot_id: None,
            id: d.id.clone(),
            name: name.into(),
            location: if d.path.is_empty() {
                d.location.clone()
            } else {
                d.path.clone()
            },
            parent: d.parent.clone(),
            photo_key: slug(name),
        });
    }
    groups
}

pub fn refresh_metrics(s: &mut RigSnapshot) {
    s.network = win32::network(&s.physical_adapters);
    s.alerts.retain(|a| a.code != "disk_full");
    let volumes = win32::volumes();
    for d in &mut s.storage {
        d.drive_letters.clear();
        d.volume_labels.clear();
        let (mut total, mut free) = (0u64, 0u64);
        for v in volumes.iter().filter(|v| v.disk == d.disk_number) {
            d.drive_letters.push(v.letter.clone());
            d.volume_labels.push(v.label.clone());
            total += v.total;
            free += v.free;
            let percent = 100.0 * v.total.saturating_sub(v.free) as f64 / v.total as f64;
            if percent >= 85.0 {
                s.alerts.push(HardwareAlert {
                    severity: Severity::Warning,
                    code: "disk_full".into(),
                    title: format!("{} is {percent:.0}% full", v.letter),
                    detail: d.friendly_name.clone(),
                    slot_id: d.slot_name.as_deref().map(|v| {
                        if v.starts_with("DIMM.2") {
                            "dimm2".into()
                        } else if d.bus_type == Bus::Sata {
                            "sata".into()
                        } else {
                            slug(v)
                        }
                    }),
                })
            }
        }
        let used = total.saturating_sub(free);
        d.used_bytes = (total > 0).then_some(used);
        d.free_bytes = (total > 0).then_some(free);
        d.used_percent = (total > 0).then(|| (100.0 * used as f64 / total as f64).round() as u8);
    }
}

pub async fn scan() -> RigSnapshot {
    let start = Instant::now();
    let mut sampler = crate::telemetry::TelemetrySampler::new();
    let mut s = RigSnapshot {
        scanned_at_ms: now_ms(),
        hostname: sysinfo::System::host_name().unwrap_or_default(),
        os_version: sysinfo::System::long_os_version().unwrap_or_default(),
        ..Default::default()
    };
    let sockets = firmware::read(&mut s);
    let devices = win32::devices();
    if devices.is_empty() || s.board.product.is_empty() {
        s.alerts.push(HardwareAlert {
            severity: Severity::Warning,
            code: "incomplete_scan".into(),
            title: "Hardware inventory incomplete".into(),
            detail: "Firmware or Plug and Play data was unavailable.".into(),
            slot_id: None,
        });
    }
    let tree: Tree<'_> = devices.iter().map(|d| (d.id.as_str(), d)).collect();
    s.physical_adapters = devices
        .iter()
        .filter(|n| n.class == "Net" && (n.id.starts_with("PCI") || n.id.starts_with("USB")))
        .map(|n| n.name.clone())
        .collect();
    let graphics_nodes = devices
        .iter()
        .filter(|d| d.class == "Display")
        .collect::<Vec<_>>();
    s.gpus = graphics_nodes.iter().map(|d| graphics(d)).collect();
    enrich(&mut s.gpus).await;
    for (node, gpu) in graphics_nodes.iter().zip(&mut s.gpus) {
        gpu.slot_id = socket_for(&sockets, node, &tree, &[SlotKind::Pcie]).map(|v| slug(&v.label));
        if let (Some(current), Some(max)) = (gpu.link_width_current, gpu.link_width_max)
            && current > 0
            && current < max
        {
            s.alerts.push(HardwareAlert {
                severity: Severity::Warning,
                code: "lane_sharing".into(),
                title: format!("GPU running at x{current} of x{max}"),
                detail: format!(
                    "{} may share PCIe lanes with another slot.",
                    gpu.display_name
                ),
                slot_id: gpu.slot_id.clone(),
            })
        }
    }
    for dev in devices.iter().filter(|d| d.class == "DiskDrive") {
        let Some((mut disk, port)) = win32::disk(dev) else {
            s.alerts.push(HardwareAlert {
                code: "disk_unavailable".into(),
                title: "Disk details unavailable".into(),
                detail: dev.name.clone(),
                ..Default::default()
            });
            continue;
        };
        describe_disk(&mut disk);
        if let Some(pci) = ancestors(dev, &tree).find(|n| n.id.starts_with("PCI")) {
            disk.pci_bus = pci.bus;
            if disk.bus_type == Bus::NVMe {
                disk.link_gen_current = pci.speed;
                disk.link_gen_max = pci.max_speed;
                disk.link_width_current = pci.width;
                disk.link_width_max = pci.max_width;
                if let (Some(speed), Some(width)) = (pci.speed, pci.width) {
                    disk.bus_summary = match pci.max_speed {
                        Some(max) if speed < max && pci.max_width == Some(width) => {
                            format!("PCIe {max}.0 x{width} (idle Gen {speed})")
                        }
                        _ => format!("PCIe {speed}.0 x{width}"),
                    };
                }
                disk.slot_name = socket_for(&sockets, pci, &tree, &[SlotKind::M2, SlotKind::Dimm2])
                    .map(|v| v.label.clone());
            }
        }
        if disk.bus_type == Bus::Sata
            && let Some(port) = port
        {
            disk.slot_name = Some(if s.board.verified() && port == 3 {
                "SATA6G_34 (Port 3)".into()
            } else {
                format!("SATA Port {port}")
            });
        }
        s.storage.push(disk);
    }
    s.storage.sort_by_key(|d| d.disk_number);
    let active = win32::active_outputs();
    for dev in devices
        .iter()
        .filter(|d| d.id.starts_with("DISPLAY") && d.class == "Monitor")
    {
        let tech = match &active {
            Some(outputs) => {
                let Some((_, tech)) = outputs.iter().find(|(id, _)| *id == dev.id) else {
                    continue;
                };
                *tech
            }
            None => Output::Other,
        };
        let parent = ancestors(dev, &tree)
            .find_map(|node| graphics_nodes.iter().position(|gpu| gpu.id == node.id))
            .and_then(|i| s.gpus.get(i));
        s.monitors
            .push(monitor(dev, parent, tech, s.board.verified()));
    }
    s.usb_controllers = usb(&devices, &tree);
    refresh_metrics(&mut s);
    crate::layouts::populate(&mut s, &sockets);
    crate::systems::populate(&mut s, &devices, &tree);
    crate::cooling::populate(&mut s, &devices, &tree);
    let reading = sampler
        .sample(s.gpus.iter().any(|g| g.vendor_name == "NVIDIA"))
        .await;
    reading.apply(&mut s);
    crate::photos::initialize(&mut s);
    s.scan_duration_ms = start.elapsed().as_millis() as u64;
    s
}
