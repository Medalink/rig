use crate::{
    model::{BoardHeader, RigSnapshot},
    scanner::{Tree, id_field},
    systems::usb_parent,
    win32::Device,
};
use serde::Serialize;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoolingInfo {
    pub headers: Vec<BoardHeader>,
    pub rgb_headers: Vec<BoardHeader>,
    pub controllers: Vec<CoolingController>,
    pub active_software: Vec<String>,
    pub sensor_sources: Vec<String>,
    pub sensor_note: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoolingController {
    id: String,
    name: String,
    vendor: String,
    kind: &'static str,
    bus: &'static str,
    location: String,
    header_slot_id: Option<String>,
    photo_key: String,
    #[serde(skip)]
    app: &'static str,
    software: Option<String>,
}

fn software() -> Vec<String> {
    let Ok(mut system) = System::new() else {
        return Vec::new();
    };
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut found = std::collections::BTreeSet::new();
    for process in system.processes().values() {
        let name = process
            .name()
            .to_string_lossy()
            .to_ascii_lowercase()
            .replace([' ', '-', '_'], "");
        let name = name.trim_end_matches(".exe");
        let label = match name {
            n if n.starts_with("lconnect") => "L-Connect 3",
            "icue" | "icuelauncher" => "iCUE",
            "fancontrol" => "FanControl",
            "hwinfo64" | "hwinfo" => "HWiNFO64",
            "librehardwaremonitor" => "LibreHardwareMonitor",
            "openhardwaremonitor" => "OpenHardwareMonitor",
            "nzxtcam" | "nzxtcamhelper" => "NZXT CAM",
            n if n.starts_with("armourycrate") => "Armoury Crate",
            "msiafterburner" => "MSI Afterburner",
            "amdryzenmaster" | "ryzenmaster" => "Ryzen Master",
            "aquasuite" | "aquacomputerservice" => "Aquasuite",
            "razersynapse" => "Razer Synapse",
            "rgbfusion" => "RGB Fusion",
            "msicenter" => "MSI Center",
            "asrrgbled" => "Polychrome RGB",
            _ => continue,
        };
        found.insert(label.to_owned());
    }
    found.into_iter().collect()
}

pub fn internal_controller(d: &Device) -> bool {
    identify(d).is_some_and(|(_, _, kind)| matches!(kind, "fan_controller" | "aio_cooler"))
}

fn identify(d: &Device) -> Option<(&str, &'static str, &'static str)> {
    let name = d.name.to_ascii_lowercase();
    let has = |values: &[&str]| values.iter().any(|n| name.contains(n));
    let vid = id_field(&d.id, "VID_", 4);
    let (vendor, app) = match vid {
        _ if has(&["lian li", "lianli", "uni fan", "hydroshift", "galahad"]) => {
            ("Lian Li", "L-Connect 3")
        }
        _ if has(&["corsair", "icue", "commander", "xeneon"]) => ("Corsair", "iCUE"),
        "1B1C" => ("Corsair", "iCUE"),
        "1E71" => ("NZXT", "NZXT CAM"),
        _ if name.contains("nzxt") => ("NZXT", "NZXT CAM"),
        _ if name.contains("kraken") && vid != "1532" => ("NZXT", "NZXT CAM"),
        "0B05" => ("ASUS", "Armoury Crate"),
        _ if has(&["asus", "aura led", "motherboard lcd", "ryujin"]) => ("ASUS", "Armoury Crate"),
        "0C70" => ("Aquacomputer", "Aquasuite"),
        _ if has(&["aquacomputer", "aqua computer", "aquaero"]) => ("Aquacomputer", "Aquasuite"),
        "1532" => ("Razer", "Razer Synapse"),
        "048D" if has(&["it570", "it571"]) => ("Gigabyte", "RGB Fusion"),
        _ if has(&["gigabyte", "rgb fusion"]) => ("Gigabyte", "RGB Fusion"),
        "0DB0" => ("MSI", "MSI Center"),
        _ if has(&["msi", "mystic light"]) => ("MSI", "MSI Center"),
        _ if has(&["asrock", "polychrome"]) => ("ASRock", "Polychrome RGB"),
        _ if name.contains("arctic") => ("ARCTIC", ""),
        _ => (d.manufacturer.as_str(), ""),
    };
    let kind = if has(&[
        "hydroshift",
        "galahad",
        "aio",
        "water cooler",
        "ryujin",
        "pump",
        "liquid freezer",
        "liquid cooler",
        "hydro series",
        "h100i",
        "h115i",
        "h150i",
        "h170i",
    ]) || (vendor == "NZXT" && name.contains("kraken"))
    {
        "aio_cooler"
    } else if has(&["xeneon", "motherboard lcd", "lcd panel", "lcd display"]) {
        "lcd_display"
    } else if has(&[
        "uni fan",
        "fan controller",
        "fan hub",
        "fan control",
        "commander",
        "icue link",
        "rgb & fan",
        "aquaero",
    ]) || vendor == "Aquacomputer" && has(&["octo", "quadro", "poweradjust"])
    {
        "fan_controller"
    } else if has(&[
        "aura led",
        "rgb controller",
        "argb controller",
        "led controller",
        "chroma addressable",
        "chroma argb",
        "chroma rgb controller",
        "mystic light",
        "rgb fusion",
        "polychrome",
        "it570",
        "it571",
        "farbwerk",
    ]) || matches!(vendor, "Gigabyte" | "MSI" | "ASRock")
        && name.contains("rgb")
        && !has(&["keyboard", "mouse", "headset"])
    {
        "rgb_controller"
    } else {
        return None;
    };
    Some((vendor, app, kind))
}

pub fn refresh_software(cooling: &mut CoolingInfo) {
    cooling.active_software = software();
    for controller in &mut cooling.controllers {
        controller.software = cooling
            .active_software
            .iter()
            .find(|v| v.as_str() == controller.app)
            .cloned();
    }
}

pub fn populate(s: &mut RigSnapshot, devices: &[Device], tree: &Tree<'_>) {
    let mut controllers: Vec<CoolingController> = Vec::new();
    for d in devices
        .iter()
        .filter(|d| d.id.starts_with("USB\\") || d.id.starts_with("HID\\"))
    {
        let Some((vendor, app, kind)) = identify(d) else {
            continue;
        };
        let usb = usb_parent(s, d, tree);
        let id = usb.map_or(&d.id, |u| &u.id);
        if controllers.iter().any(|v| v.id == *id) {
            continue;
        }
        let location = usb.map_or_else(
            || {
                if d.path.is_empty() {
                    &d.location
                } else {
                    &d.path
                }
            },
            |u| &u.location,
        );
        let photo_key = usb.map(|u| u.photo_key.clone()).unwrap_or_default();
        let header_slot_id = usb.and_then(|u| u.header_slot_id.clone());
        controllers.push(CoolingController {
            id: id.clone(),
            name: d.name.clone(),
            vendor: vendor.into(),
            kind,
            bus: if d.id.starts_with("HID") {
                "HID"
            } else {
                "USB"
            },
            location: location.clone(),
            header_slot_id,
            photo_key,
            app,
            software: None,
        });
    }
    s.cooling.controllers = controllers;
    refresh_software(&mut s.cooling);
}
