use crate::{
    model::{BoardHeader, HeaderKind, RigSnapshot, UsbPeripheral},
    scanner::{Tree, ancestors, id_field},
    win32::{self, Device},
};
use serde::Serialize;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSystemsInfo {
    pub pcie_devices: Vec<PcieDeviceEntry>,
    pub audio: AudioSystemInfo,
    pub firmware: FirmwareSecurityInfo,
    pub power: PowerSystemInfo,
    pub internal_headers: Vec<BoardHeader>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PcieDeviceEntry {
    name: String,
    category: &'static str,
    vendor_id: String,
    device_id: String,
    bus: Option<u32>,
    link_summary: String,
    slot_id: Option<String>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSystemInfo {
    controllers: Vec<AudioController>,
    endpoints: Vec<String>,
    front_header: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct AudioController {
    name: String,
    manufacturer: String,
    bus: String,
    status: String,
    photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareSecurityInfo {
    bios_vendor: String,
    bios_version: String,
    bios_date: String,
    smbios_version: String,
    pub chassis_type: String,
    secure_boot: Option<bool>,
    tpm_present: bool,
    tpm_name: String,
    vbs_enabled: Option<bool>,
    power_plan: String,
    pub uptime_secs: u64,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerSystemInfo {
    pub ac_online: Option<bool>,
    pub battery_percent: Option<u8>,
    pub battery_charging: bool,
    pub battery_runtime_mins: Option<u32>,
    ups_devices: Vec<UpsDevice>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpsDevice {
    name: String,
    vendor: String,
    detail: String,
    photo_key: String,
}

fn enabled(path: &str, key: &str) -> Option<bool> {
    let bytes = win32::registry(path, key);
    Some(u32::from_le_bytes(bytes.try_into().ok()?) != 0)
}

fn firmware(s: &RigSnapshot, devices: &[Device]) -> FirmwareSecurityInfo {
    let tpm = devices
        .iter()
        .find(|d| d.id.starts_with(r"ACPI\MSFT0101"))
        .or_else(|| {
            devices.iter().find(|d| {
                d.class == "SecurityDevices"
                    && (d.name.contains("Trusted Platform Module") || d.name.contains("TPM"))
            })
        });
    let vbs = enabled(
        r"SYSTEM\CurrentControlSet\Control\DeviceGuard",
        "EnableVirtualizationBasedSecurity",
    );
    let hvci = enabled(
        r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity",
        "Enabled",
    );
    FirmwareSecurityInfo {
        bios_vendor: s.board.bios_vendor.clone(),
        bios_version: s.board.bios_version.clone(),
        bios_date: s.board.bios_date.clone(),
        smbios_version: s.board.smbios_version.clone(),
        chassis_type: s.systems.firmware.chassis_type.clone(),
        secure_boot: enabled(
            r"SYSTEM\CurrentControlSet\Control\SecureBoot\State",
            "UEFISecureBootEnabled",
        ),
        tpm_present: tpm.is_some(),
        tpm_name: tpm.map(|d| d.name.clone()).unwrap_or_default(),
        vbs_enabled: vbs.or(hvci),
        power_plan: win32::power_plan(),
        uptime_secs: 0,
    }
}

fn pci(s: &RigSnapshot, d: &Device) -> Option<PcieDeviceEntry> {
    let vendor = id_field(&d.id, "VEN_", 4);
    let device = id_field(&d.id, "DEV_", 4);
    let family = match (vendor, device) {
        ("1022", "43F4" | "43F5" | "43F6" | "43FD") => "AMD Promontory21",
        ("1B21", "2421" | "2423" | "2425" | "2426") => "ASMedia ASM4242",
        _ => "",
    };
    let name = d.name.to_ascii_lowercase();
    let category = match d.class.as_str() {
        "Display" => "GPU",
        "Net" => "Network",
        "SCSIAdapter" | "HDC" | "Storage" => "Storage",
        "USB" | "USB4" => "USB / USB4",
        "MEDIA" => "Audio",
        _ if name.contains("audio") => "Audio",
        _ if family == "ASMedia ASM4242" => "USB / USB4",
        _ if !family.is_empty()
            || name.contains("smbus")
            || name.contains("pch")
            || d.class == "SecurityDevices" =>
        {
            "Chipset"
        }
        _ if matches!(
            name.as_str(),
            "pci standard host cpu bridge" | "pci express root port"
        ) =>
        {
            return None;
        }
        _ => "Bridge / System",
    };
    let gpu = s.gpus.iter().find(|g| {
        category == "GPU"
            && d.bus.is_some()
            && g.pci_bus == d.bus
            && g.pci_id == format!("{vendor}:{device}")
    });
    let drive = s
        .storage
        .iter()
        .position(|disk| category == "Storage" && d.bus.is_some() && disk.pci_bus == d.bus);
    let slot_id = gpu.and_then(|g| g.slot_id.clone()).or_else(|| {
        drive.and_then(|i| {
            s.slots
                .iter()
                .find(|slot| slot.drive_indices.contains(&i))
                .map(|v| v.id.clone())
        })
    });
    let speed = gpu.and_then(|g| g.link_gen_current).or(d.speed);
    let width = gpu.and_then(|g| g.link_width_current).or(d.width);
    let max = gpu.and_then(|g| g.link_width_max).or(d.max_width);
    let nvme = drive
        .and_then(|i| s.storage.get(i))
        .filter(|d| d.bus_type == crate::model::Bus::NVMe && !d.bus_summary.is_empty());
    let link_summary = match (nvme, speed, width) {
        (Some(disk), _, _) => disk.bus_summary.clone(),
        (_, Some(gen_num), Some(w)) => {
            let mut text = format!("PCIe {gen_num}.0 x{w}");
            if let Some(m) = max.filter(|m| *m > w) {
                text.push_str(&format!(" / x{m}"));
            }
            text
        }
        _ => String::new(),
    };
    Some(PcieDeviceEntry {
        name: if family.is_empty() {
            d.name.clone()
        } else {
            format!("{family} · {}", d.name)
        },
        category,
        vendor_id: vendor.into(),
        device_id: device.into(),
        bus: d.bus,
        link_summary,
        slot_id,
    })
}

pub fn usb_parent<'s>(
    s: &'s RigSnapshot,
    d: &Device,
    tree: &Tree<'_>,
) -> Option<&'s UsbPeripheral> {
    ancestors(d, tree).find_map(|node| {
        s.usb_controllers
            .iter()
            .flat_map(|g| &g.devices)
            .find(|u| u.id == node.id)
    })
}

fn ups(d: &Device, usb: Option<&UsbPeripheral>) -> Option<UpsDevice> {
    let vendor = match id_field(&d.id, "VID_", 4) {
        "0764" => "CyberPower",
        "051D" => "APC",
        "0463" => "Eaton",
        "09AE" => "Tripp Lite",
        _ if d.class == "Battery" && (d.id.starts_with("HID") || d.name.contains("UPS")) => {
            &d.manufacturer
        }
        _ => return None,
    };
    if d.class != "Battery" && !(d.id.starts_with("HID") && d.name.to_uppercase().contains("UPS")) {
        return None;
    }
    Some(UpsDevice {
        name: d.name.clone(),
        vendor: vendor.into(),
        detail: usb
            .map(|u| u.name.clone())
            .unwrap_or_else(|| d.location.clone()),
        photo_key: usb.map(|u| u.photo_key.clone()).unwrap_or_default(),
    })
}

pub fn populate(s: &mut RigSnapshot, devices: &[Device], tree: &Tree<'_>) {
    let mut audio = AudioSystemInfo {
        front_header: s
            .board_headers
            .iter()
            .find(|h| h.kind == HeaderKind::Audio && !h.id.starts_with("spdif"))
            .map(|h| h.designator.clone()),
        ..Default::default()
    };
    let mut power = win32::power_status();
    let mut pcie_devices = Vec::new();
    for d in devices {
        if d.id.starts_with("PCI\\")
            && let Some(entry) = pci(s, d)
        {
            pcie_devices.push(entry);
        }
        if d.class == "AudioEndpoint" && d.problem.unwrap_or_default() == 0 && !d.name.is_empty() {
            audio.endpoints.push(d.name.clone());
        }
        if d.class.eq_ignore_ascii_case("MEDIA") || d.id.starts_with("HDAUDIO\\") {
            if d.name == "Microsoft Streaming Service Proxy" {
                continue;
            }
            let bus = d.id.split('\\').next().unwrap_or_default();
            let usb = usb_parent(s, d, tree)
                .filter(|u| bus == "USB" && !crate::photos::is_non_physical(&u.photo_key));
            audio.controllers.push(AudioController {
                name: d.name.clone(),
                manufacturer: d.manufacturer.clone(),
                bus: bus.into(),
                status: match d.problem {
                    Some(0) => "OK".into(),
                    Some(n) => format!("Problem {n}"),
                    None => "Present".into(),
                },
                photo_key: usb.map(|u| u.photo_key.clone()).unwrap_or_default(),
            });
        }
        if (d.class == "Battery" || d.id.starts_with("HID\\"))
            && let Some(item) = ups(d, usb_parent(s, d, tree))
        {
            power.ups_devices.push(item);
        }
    }
    audio.endpoints.sort();
    audio.endpoints.dedup();
    pcie_devices.sort_by(|a, b| (a.category, a.bus, &a.name).cmp(&(b.category, b.bus, &b.name)));
    s.systems = BoardSystemsInfo {
        pcie_devices,
        audio,
        firmware: firmware(s, devices),
        power,
        internal_headers: Vec::new(),
    };
}

pub fn refresh_power(systems: &mut BoardSystemsInfo) {
    let mut power = win32::power_status();
    power.ups_devices = std::mem::take(&mut systems.power.ups_devices);
    systems.power = power;
    systems.firmware.power_plan = win32::power_plan();
}
