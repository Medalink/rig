use crate::{
    firmware::Socket,
    model::{
        BoardSlot, Bus, ConnectedDevice, Controller, HeaderKind, LayoutMeta, Output, PortKind,
        PortStatus, RearPort, RigSnapshot, SlotKind as K, SlotRect, SlotStatus as Status, Source,
        slug,
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::PathBuf,
};

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Calibration {
    #[serde(default)]
    slots: HashMap<String, SlotRect>,
    #[serde(default)]
    rear_ports: HashMap<String, SlotRect>,
    #[serde(default)]
    extra_rects: HashMap<String, Vec<SlotRect>>,
}

pub fn local_root() -> io::Result<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join("Rig"))
        .ok_or_else(|| io::Error::other("LOCALAPPDATA unavailable"))
}
fn path(key: &str) -> io::Result<PathBuf> {
    if key.is_empty() || key.len() > 180 || slug(key) != key {
        return Err(io::Error::other("Board identifier unavailable"));
    }
    Ok(local_root()?.join("layouts").join(format!("{key}.json")))
}
impl Calibration {
    fn valid(&self, s: &RigSnapshot) -> bool {
        let valid = |r: &SlotRect| {
            r.x >= 0. && r.y >= 0. && r.w > 0. && r.h > 0. && r.x + r.w <= 100. && r.y + r.h <= 100.
        };
        self.slots
            .iter()
            .all(|(id, r)| valid(r) && s.slots.iter().any(|v| v.id == *id))
            && self
                .rear_ports
                .iter()
                .all(|(id, r)| valid(r) && s.rear_ports.iter().any(|v| v.id == *id))
            && self.extra_rects.iter().all(|(id, rs)| {
                rs.len() <= 32 && rs.iter().all(valid) && s.rear_ports.iter().any(|v| v.id == *id)
            })
            && disjoint(
                s.slots
                    .iter()
                    .map(|v| *self.slots.get(&v.id).unwrap_or(&v.rect)),
            )
            && disjoint(s.rear_ports.iter().flat_map(|p| {
                std::iter::once(*self.rear_ports.get(&p.id).unwrap_or(&p.rect)).chain(
                    self.extra_rects
                        .get(&p.id)
                        .unwrap_or(&p.extra_rects)
                        .iter()
                        .copied(),
                )
            }))
    }
}
pub fn save(s: &RigSnapshot, calibration: Option<Calibration>) -> io::Result<()> {
    let file = path(&s.layout_meta.board_key)?;
    if let Some(data) = calibration {
        if !data.valid(s) {
            return Err(io::Error::other(
                "Unknown slot, overlapping rectangles or coordinates outside 0..100",
            ));
        }
        fs::create_dir_all(
            file.parent()
                .ok_or_else(|| io::Error::other("Missing layout directory"))?,
        )?;
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(&data)?)?;
        fs::rename(tmp, file)
    } else {
        match fs::remove_file(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

fn rect([x, y, w, h]: [f64; 4]) -> SlotRect {
    SlotRect { x, y, w, h }
}
fn measured(id: &str) -> Option<SlotRect> {
    Some(rect(match id {
        "lcd" => [2.5, 6.5, 26., 47.],
        "cpu" => [40.5, 21., 20., 24.5],
        "ram" => [68.5, 8.5, 12., 45.5],
        "dimm2" => [84.5, 12., 5.5, 43.],
        "m-2-1" => [15., 57.5, 46., 7.5],
        "pciex16-1" => [18.5, 66., 36., 3.8],
        "m-2-2" => [16., 72.5, 41., 6.5],
        "m-2-3" => [16., 81.5, 41., 6.5],
        "pciex16-2" => [18.5, 91.2, 36., 3.6],
        "sata" => [94.5, 71.5, 5., 9.5],
        "usb-1213" => [55.2, 95., 6.2, 4.2],
        "slimsas" => [62.8, 93.8, 5.4, 4.8],
        "usb-1415" => [69.8, 95., 6.2, 4.2],
        "m-2-wifi" => [2., 55., 10., 5.],
        "cooling-top" => [42., 1.5, 22., 4.8],
        "cooling-right" => [91.5, 56.5, 7.8, 12.5],
        "argb-headers" => [77.5, 95., 11.5, 4.2],
        "front-panel" => [91.5, 83., 7.8, 10.5],
        _ => return None,
    }))
}
fn place(s: &mut RigSnapshot) {
    let (cx, w, ram, y) = match s.board.form_factor_guess.as_str() {
        "ITX" => (31., 32., 73., 52.),
        "mATX" => (35., 27., 70., 50.),
        "E-ATX" => (40., 21., 67., 55.),
        _ => (37., 24., 69., 53.),
    };
    let verified = s.board.verified();
    let mut placed = HashSet::new();
    let mut rows = Vec::new();
    for slot in &mut s.slots {
        if verified {
            if let Some(measurement) = measured(&slot.id)
                && placed.insert(slot.id.as_str())
            {
                slot.rect = measurement;
            } else {
                rows.push((&mut slot.rect, slot.kind));
            }
            continue;
        }
        slot.rect = rect(match slot.kind {
            K::Cpu => [cx, 14., w, w],
            K::Ram => [ram, 6., 12., y - 9.],
            K::Dimm2 => [86., 9., 5., y - 12.],
            K::Sata => [91., 64., 7., 18.],
            K::UsbHeader => [46., 94., 27., 5.],
            K::FanHeader => [32., 1., 30., 4.],
            K::RgbHeader => [75., 94., 20., 5.],
            K::Wifi if placed.insert("wifi") => [5., 39., 12., 6.],
            _ => {
                rows.push((&mut slot.rect, slot.kind));
                continue;
            }
        })
    }
    let (left, top, width) = if verified {
        (65., 57., 26.)
    } else {
        (14., y, 50.)
    };
    let step = (93. - top) / rows.len().max(1) as f64;
    for (i, (area, kind)) in rows.into_iter().enumerate() {
        let height = if kind == K::Pcie { 4. } else { 7. };
        *area = rect([
            left,
            top + step * i as f64,
            width,
            (step * 0.78).min(height),
        ]);
    }
}
fn slot(id: &str, label: &str, kind: K) -> BoardSlot {
    BoardSlot {
        id: id.into(),
        label: label.into(),
        kind,
        ..Default::default()
    }
}
fn populated(v: &mut BoardSlot, name: &str, key: &str) {
    if v.status != Status::SharedLanes {
        v.status = Status::Populated
    }
    if !v.part_title.is_empty() {
        v.part_title.push_str(" · ")
    }
    v.part_title.push_str(name);
    if !key.is_empty() && !v.photo_keys.iter().any(|k| k == key) {
        v.photo_keys.push(key.into())
    }
}
fn map_headers(s: &mut RigSnapshot, slots: &mut Vec<BoardSlot>) {
    use HeaderKind as H;
    let verified = s.board.verified();
    for h in &mut s.board_headers {
        let id = match (verified, h.kind, h.id.as_str()) {
            (true, H::Fan, "cpu-fan" | "cpu-opt" | "rad-fan1" | "rad-fan2") => "cooling-top",
            (true, H::Fan | H::Pump | H::ThermalSensor, _) => "cooling-right",
            (true, H::Rgb, _) => "argb-headers",
            (true, H::Usb, "usb-1213" | "usb-1415") => h.id.as_str(),
            (true, H::Usb | H::Audio | H::FrontPanel, _) => "front-panel",
            (true, H::Storage, "slimsas") => "slimsas",
            (_, H::Storage, name) if name.starts_with("sata") => "sata",
            (false, H::Usb, _) => "usb",
            (false, H::Fan | H::Pump | H::ThermalSensor, _) => "fan-headers",
            (false, H::Rgb, _) => "rgb-headers",
            _ => continue,
        };
        h.slot_id = Some(id.into());
        if h.kind == H::Usb
            && let Some(v) = slots
                .iter()
                .find(|v| v.id == id && !v.part_title.is_empty())
        {
            h.connected_summary = Some(v.part_title.clone());
        }
        if h.kind == H::Storage
            && let Some(d) = s.storage.iter().find(|d| {
                d.slot_name
                    .as_ref()
                    .is_some_and(|n| n.split_whitespace().next() == Some(&h.designator))
            })
        {
            h.connected_summary = Some(d.friendly_name.clone());
        }
    }
    let groups: &[_] = if verified {
        &[
            ("cooling-top", "CPU & RAD Fans", K::FanHeader),
            ("cooling-right", "Pump & Chassis Fans", K::FanHeader),
            ("argb-headers", "ARGB Headers", K::RgbHeader),
            ("front-panel", "F_PANEL & Front USB", K::UsbHeader),
        ]
    } else {
        &[
            ("fan-headers", "Fans & Pumps", K::FanHeader),
            ("rgb-headers", "RGB Headers", K::RgbHeader),
        ]
    };
    for &(id, label, kind) in groups {
        let mut v = slot(id, label, kind);
        v.detail = s
            .board_headers
            .iter()
            .filter(|h| h.slot_id.as_deref() == Some(id))
            .map(|h| h.designator.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if verified || !v.detail.is_empty() {
            v.status = Status::Onboard;
            slots.push(v);
        }
    }
}
fn board_slots(s: &mut RigSnapshot, sockets: &[Socket]) -> Vec<BoardSlot> {
    let mut cpu = slot("cpu", "CPU", K::Cpu);
    populated(&mut cpu, &s.cpu.name, &s.cpu.photo_key);
    cpu.bus_summary = s.cpu.socket.clone();
    cpu.detail = format!("{} cores / {} threads", s.cpu.cores, s.cpu.threads);
    let mut ram = slot("ram", "DIMM", K::Ram);
    for module in &s.memory.slots {
        if module.populated && ram.status == Status::Empty {
            populated(&mut ram, &module.display_name, &module.photo_key)
        }
    }
    ram.detail = s
        .memory
        .slots
        .iter()
        .map(|m| {
            if m.populated {
                format!(
                    "{} {} GiB · {} MT/s",
                    m.locator,
                    m.capacity_bytes >> 30,
                    m.configured_mt
                )
            } else {
                format!("{} empty", m.locator)
            }
        })
        .collect::<Vec<_>>()
        .join(" / ");
    let mut slots = vec![cpu, ram];
    if s.board.verified() {
        let mut lcd = slot("lcd", "5″ LCD", K::Lcd);
        lcd.status = Status::Onboard;
        slots.push(lcd);
        slots.push(slot("slimsas", "SLIMSAS", K::Slimsas))
    }
    let mut expansion = Vec::new();
    for socket in sockets {
        if socket.kind == K::Sata {
            continue;
        }
        let mut v = if socket.kind == K::Dimm2 {
            if slots.iter().any(|v| v.kind == K::Dimm2) {
                continue;
            }
            slot("dimm2", "DIMM.2", K::Dimm2)
        } else {
            slot(&slug(&socket.label), &socket.label, socket.kind)
        };
        if socket.used {
            v.status = Status::Populated
        }
        v.bus_summary = socket
            .bus
            .filter(|b| *b > 0)
            .map(|b| format!("Bus {b}"))
            .unwrap_or_default();
        if matches!(v.kind, K::M2 | K::Pcie | K::Other) {
            expansion.push(v)
        } else {
            slots.push(v)
        }
    }
    if s.gpus
        .iter()
        .any(|g| !g.is_integrated && g.slot_id.is_none())
    {
        expansion.push(slot("pcie", "PCIe", K::Pcie))
    }
    if s.storage
        .iter()
        .any(|d| d.bus_type == Bus::NVMe && d.slot_name.is_none())
    {
        let mut v = slot("nvme", "NVMe", K::M2);
        v.note = Some("Firmware did not identify the physical socket.".into());
        expansion.push(v)
    }
    expansion.sort_by_key(|v| match v.kind {
        K::M2 => 0,
        K::Pcie => 1,
        _ => 2,
    });
    if let Some(i) = expansion.iter().position(|v| v.kind == K::Pcie)
        && i > 1
    {
        expansion[1..=i].rotate_right(1)
    }
    slots.extend(expansion);
    slots.push(slot(
        "sata",
        if s.board.verified() {
            "SATA6G_1–4"
        } else {
            "SATA"
        },
        K::Sata,
    ));
    let mut headers = if s.board.verified() {
        vec![
            slot("usb-1213", "USB_1213", K::UsbHeader),
            slot("usb-1415", "USB_1415", K::UsbHeader),
        ]
    } else {
        vec![slot("usb", "USB headers", K::UsbHeader)]
    };
    for g in s
        .usb_controllers
        .iter_mut()
        .filter(|g| g.kind == Controller::Internal)
    {
        for d in &mut g.devices {
            if !d.name.contains("Bluetooth")
                && !d.name.contains("Motherboard")
                && !d.name.contains("AURA")
                && d.name != "USB Audio"
            {
                let root_port = d
                    .location
                    .split("#USB(")
                    .nth(1)
                    .and_then(|path| path.split_once(')'))
                    .and_then(|(port, _)| port.parse::<u32>().ok());
                let index = match (headers.len(), root_port) {
                    (1, _) | (_, Some(11 | 12)) => 0,
                    (_, Some(13 | 14)) => 1,
                    _ => continue,
                };
                d.header_slot_id = Some(headers[index].id.clone());
                populated(&mut headers[index], &d.name, &d.photo_key)
            }
        }
    }
    slots.extend(headers);
    for (i, d) in s.storage.iter().enumerate() {
        let target = match d.bus_type {
            Bus::Sata => "sata".to_owned(),
            Bus::NVMe => match &d.slot_name {
                Some(label) if label.contains("DIMM.2") => "dimm2".into(),
                Some(label) => slug(label),
                None => "nvme".into(),
            },
            _ => continue,
        };
        if let Some(v) = slots.iter_mut().find(|v| v.id == target) {
            populated(v, &d.friendly_name, &d.photo_key);
            v.drive_indices.push(i);
            v.bus_summary = if v.kind == K::Dimm2 && v.drive_indices.len() > 1 {
                "DIMM.2".into()
            } else if !d.bus_summary.is_empty() {
                d.bus_summary.clone()
            } else {
                d.slot_name.clone().unwrap_or_default()
            };
            v.part_subtitle = d.drive_letters.join(" ");
        }
    }
    if s.board.verified()
        && let Some(sata) = slots.iter_mut().find(|v| v.kind == K::Sata)
    {
        let open = 4usize.saturating_sub(sata.drive_indices.len());
        sata.detail = format!("{open} of 4 SATA ports open");
    }
    for g in s.gpus.iter().filter(|g| !g.is_integrated) {
        if let Some(v) = slots
            .iter_mut()
            .find(|v| g.slot_id.as_deref().unwrap_or("pcie") == v.id)
        {
            populated(v, &g.display_name, &g.photo_key);
            if let (Some(speed), Some(width)) = (g.link_gen_current, g.link_width_current) {
                v.bus_summary = format!("PCIe {speed}.0 x{width}");
                if let Some(max) = g.link_width_max.filter(|&max| width < max) {
                    v.bus_summary.push_str(&format!(" / x{max}"));
                    v.status = Status::SharedLanes;
                    v.note = Some("Reduced PCIe link width".into())
                }
            }
        }
    }
    if s.board.verified()
        && slots
            .iter()
            .any(|v| v.id == "pciex16-1" && v.status == Status::SharedLanes)
    {
        for v in &mut slots {
            if matches!(v.id.as_str(), "m-2-2" | "m-2-3" | "pciex16-2")
                && v.status == Status::Populated
            {
                v.status = Status::SharedLanes;
                v.note = Some("Shares CPU lanes with PCIEX16_1".into())
            }
        }
    }
    map_headers(s, &mut slots);
    slots
}

fn rear(s: &RigSnapshot) -> Vec<RearPort> {
    use PortKind as P;
    let verified = s.board.verified();
    let specs = if verified {
        vec![
            (
                "utility",
                "Clear CMOS & BIOS FlashBack",
                P::Utility,
                [5.5, 30., 9.5, 44.],
            ),
            ("hdmi", "HDMI", P::Hdmi, [16., 50., 5.5, 35.]),
            ("c1", "USB4 #1", P::Usb4, [26.2, 72., 8.5, 15.]),
            ("c2", "USB4 #2", P::Usb4, [39.2, 72., 8.5, 15.]),
            ("lan10", "10G LAN", P::Lan, [38.5, 26., 10.5, 22.]),
            ("lan5", "5G LAN", P::Lan, [52., 26., 10.5, 22.]),
            ("cluster", "USB 10G", P::Usb, [26.2, 19., 8.5, 48.]),
            ("radio", "Q-Antenna", P::Wifi, [80.5, 18., 6.5, 64.]),
            ("audio", "Audio", P::Audio, [89.2, 21., 6.5, 65.]),
        ]
    } else {
        vec![
            ("hdmi", "HDMI", P::Hdmi, [3., 12., 9., 76.]),
            ("dp", "DisplayPort", P::Dp, [14., 12., 9., 76.]),
            ("cluster", "USB", P::Usb, [25., 12., 23., 76.]),
            ("usb4", "USB-C", P::Usb4, [50., 12., 10., 76.]),
            ("lan", "LAN", P::Lan, [62., 12., 10., 76.]),
            ("radio", "Wi-Fi", P::Wifi, [74., 12., 9., 76.]),
            ("audio", "Audio", P::Audio, [85., 12., 12., 76.]),
        ]
    };
    let mut ports = Vec::new();
    for (id, label, kind, area) in specs {
        let mut port = RearPort {
            id: id.into(),
            label: label.into(),
            kind,
            rect: rect(area),
            ..Default::default()
        };
        if verified && kind == P::Usb {
            port.extra_rects = vec![
                rect([39.2, 53., 9.6, 14.5]),
                rect([52., 53., 9.6, 34.]),
                rect([69., 19., 8.8, 68.]),
            ]
        }
        match kind {
            P::Utility => port.status = PortStatus::Utility,
            P::Hdmi | P::Dp | P::Usb4 => {
                let tech = match kind {
                    P::Hdmi => Output::Hdmi,
                    P::Dp => Output::DisplayPort,
                    _ => Output::UsbC,
                };
                for (n, m) in s
                    .monitors
                    .iter()
                    .filter(|m| m.is_igpu && m.output_tech == tech)
                    .enumerate()
                {
                    if id == "c1" && n != 0 || id == "c2" && n != 1 {
                        continue;
                    }
                    port.controller = m.parent_gpu.clone();
                    port.devices.push(ConnectedDevice {
                        name: m.model.clone(),
                        detail: m.parent_gpu.clone(),
                        photo_key: m.photo_key.clone(),
                    });
                }
            }
            P::Lan | P::Wifi => {
                for a in &s.network {
                    if a.is_wifi != (kind == P::Wifi)
                        || id == "lan10" && !a.description.contains("10G")
                        || id == "lan5" && !a.description.contains("5G")
                    {
                        continue;
                    }
                    port.controller = a.description.clone();
                    if a.status == "up" {
                        port.devices.push(ConnectedDevice {
                            name: a.name.clone(),
                            detail: format!("{} Mbps", a.link_speed_mbps),
                            photo_key: String::new(),
                        })
                    }
                }
            }
            P::Usb | P::Audio => {
                for group in &s.usb_controllers {
                    for device in &group.devices {
                        if kind == P::Usb
                            && matches!(group.kind, Controller::Cpu | Controller::Chipset)
                            || kind == P::Audio && device.name == "USB Audio"
                        {
                            port.devices.push(ConnectedDevice {
                                name: device.name.clone(),
                                detail: group.name.clone(),
                                photo_key: device.photo_key.clone(),
                            })
                        }
                    }
                }
            }
        }
        if kind == P::Wifi
            && let Some(radio) = s
                .usb_controllers
                .iter()
                .flat_map(|g| &g.devices)
                .find(|v| v.name.contains("Bluetooth"))
        {
            port.devices.push(ConnectedDevice {
                name: radio.name.clone(),
                detail: "Bluetooth adapter present".into(),
                photo_key: radio.photo_key.clone(),
            });
        }
        if !port.devices.is_empty() {
            port.status = PortStatus::Populated;
            port.summary = port
                .devices
                .iter()
                .map(|d| d.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            port.photo_keys = port
                .devices
                .iter()
                .filter(|d| !d.photo_key.is_empty())
                .map(|d| d.photo_key.clone())
                .collect()
        }
        ports.push(port);
    }
    ports
}

pub fn refresh_ports(s: &mut RigSnapshot) {
    let old = std::mem::take(&mut s.rear_ports);
    s.rear_ports = rear(s);
    for (new, previous) in s.rear_ports.iter_mut().zip(old) {
        new.rect = previous.rect;
        new.extra_rects = previous.extra_rects
    }
}
fn disjoint(mut areas: impl Iterator<Item = SlotRect> + Clone) -> bool {
    while let Some(a) = areas.next() {
        if areas
            .clone()
            .any(|b| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h)
        {
            return false;
        }
    }
    true
}

pub fn populate(s: &mut RigSnapshot, sockets: &[Socket]) {
    s.slots = board_slots(s, sockets);
    place(s);
    s.rear_ports = rear(s);
    debug_assert!(
        disjoint(s.slots.iter().map(|slot| slot.rect)),
        "Separate overlapping motherboard rectangles in measured or place"
    );
    debug_assert!(
        disjoint(s.rear_ports.iter().flat_map(|port| {
            std::iter::once(port.rect).chain(port.extra_rects.iter().copied())
        })),
        "Separate overlapping rear port rectangles in rear, including extra_rects"
    );
    s.layout_meta = LayoutMeta {
        board_key: s.board.photo_key.clone(),
        source: if s.board.verified() {
            Source::Verified
        } else {
            Source::Heuristic
        },
        calibrated: false,
    };
    let Ok(file) = path(&s.layout_meta.board_key) else {
        return;
    };
    let Ok(bytes) = fs::read(file) else { return };
    let Ok(mut custom) = serde_json::from_slice::<Calibration>(&bytes) else {
        return;
    };
    if s.board.verified() {
        custom.slots.remove("usb");
        if let Some(extra) = custom.extra_rects.get_mut("cluster")
            && extra.len() == 2
            && let Some(usb) = s.rear_ports.iter().find(|port| port.id == "cluster")
        {
            extra.splice(..1, usb.extra_rects.iter().take(2).copied());
        }
    }
    if !custom.valid(s) {
        return;
    }
    for slot in &mut s.slots {
        if let Some(r) = custom.slots.get(&slot.id) {
            slot.rect = *r
        }
    }
    for port in &mut s.rear_ports {
        if let Some(r) = custom.rear_ports.get(&port.id) {
            port.rect = *r
        }
        if let Some(extra) = custom.extra_rects.get(&port.id) {
            port.extra_rects.clone_from(extra)
        }
    }
    s.layout_meta.calibrated = true;
    s.layout_meta.source = Source::Custom
}
