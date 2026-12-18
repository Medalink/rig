use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]

pub enum Bus {
    #[default]
    Other,
    NVMe,
    #[serde(rename = "SATA")]
    Sata,
    #[serde(rename = "USB")]
    Usb,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]

pub enum Media {
    #[default]
    Unknown,
    #[serde(rename = "SSD")]
    Ssd,
    #[serde(rename = "HDD")]
    Hdd,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]

pub enum Output {
    #[default]
    Other,
    DisplayPort,
    #[serde(rename = "HDMI")]
    Hdmi,
    #[serde(rename = "USB-C / DP Alt Mode")]
    UsbC,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotKind {
    #[default]
    Other,
    Cpu,
    Ram,
    M2,
    Dimm2,
    Pcie,
    Sata,
    Slimsas,
    UsbHeader,
    FanHeader,
    RgbHeader,
    Lcd,
    Wifi,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SlotStatus {
    #[default]
    Empty,
    Populated,
    SharedLanes,
    Onboard,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PortKind {
    #[default]
    Utility,
    Lan,
    Usb4,
    Usb,
    Hdmi,
    Dp,
    Wifi,
    Audio,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PortStatus {
    #[default]
    Empty,
    Populated,
    Utility,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Controller {
    #[default]
    Chipset,
    Cpu,
    Usb4,
    Internal,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    #[default]
    Info,
    Warning,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    #[default]
    Heuristic,
    Verified,
    Custom,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    #[default]
    Updated,
    Added,
    Removed,
}

#[derive(Clone, Copy, Default, Serialize, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhotoStatus {
    #[default]
    Missing,
    Cached,
    Fetching,
    Failed,
}
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RigSnapshot {
    pub scanned_at_ms: u64,
    pub scan_duration_ms: u64,
    pub hostname: String,
    pub os_version: String,
    pub board: BoardInfo,
    pub board_headers: Vec<BoardHeader>,
    pub cooling: crate::cooling::CoolingInfo,
    pub systems: crate::systems::BoardSystemsInfo,
    pub telemetry: crate::telemetry::RigTelemetry,
    pub cpu: CpuInfo,
    pub memory: MemoryInfo,
    pub gpus: Vec<GpuInfo>,
    pub storage: Vec<StorageDrive>,
    pub slots: Vec<BoardSlot>,
    pub rear_ports: Vec<RearPort>,
    pub monitors: Vec<MonitorInfo>,
    #[serde(skip)]
    pub physical_adapters: Vec<String>,
    pub network: Vec<NetworkAdapter>,
    pub usb_controllers: Vec<UsbControllerGroup>,
    pub alerts: Vec<HardwareAlert>,
    pub layout_meta: LayoutMeta,
    pub recent_changes: Vec<HardwareChangeEvent>,
    pub photos: HashMap<String, PhotoAsset>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardInfo {
    pub manufacturer: String,
    pub product: String,
    pub version: String,
    pub serial: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub smbios_version: String,
    pub form_factor_guess: String,
    pub photo_key: String,
    pub rear_io_photo_key: String,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum HeaderKind {
    Fan,
    Pump,
    ThermalSensor,
    Rgb,
    Usb,
    Storage,
    Audio,
    FrontPanel,
    Other,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardHeader {
    pub id: String,
    pub designator: String,
    pub kind: HeaderKind,
    pub category_label: String,
    pub slot_id: Option<String>,
    pub connected_summary: Option<String>,
    pub live_value: Option<f32>,
    pub live_unit: Option<String>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CpuInfo {
    pub name: String,
    pub socket: String,
    pub cores: u32,
    pub threads: u32,
    pub max_mhz: u32,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryInfo {
    pub total_bytes: u64,
    pub total_slots: u32,
    pub slots: Vec<MemorySlot>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemorySlot {
    pub locator: String,
    pub bank: String,
    pub populated: bool,
    pub manufacturer: String,
    pub display_name: String,
    pub part_number: String,
    pub capacity_bytes: u64,
    pub speed_mt: u32,
    pub configured_mt: u32,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub vendor_name: String,
    pub display_name: String,
    pub pci_bus: Option<u32>,
    pub slot_id: Option<String>,
    pub pci_id: String,
    pub subsys_id: String,
    pub vram_bytes: Option<u64>,
    pub driver_version: String,
    pub vbios: String,
    pub link_gen_current: Option<u32>,
    pub link_gen_max: Option<u32>,
    pub link_width_current: Option<u32>,
    pub link_width_max: Option<u32>,
    pub is_integrated: bool,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageDrive {
    pub disk_number: u32,
    pub model: String,
    pub friendly_name: String,
    pub brand: String,
    pub bus_type: Bus,
    pub bus_summary: String,
    pub media_type: Media,
    pub slot_name: Option<String>,
    pub pci_bus: Option<u32>,
    pub link_gen_current: Option<u32>,
    pub link_gen_max: Option<u32>,
    pub link_width_current: Option<u32>,
    pub link_width_max: Option<u32>,
    pub size_bytes: u64,
    pub used_bytes: Option<u64>,
    pub free_bytes: Option<u64>,
    pub used_percent: Option<u8>,
    pub drive_letters: Vec<String>,
    pub volume_labels: Vec<String>,
    pub partitions: Vec<PartitionInfo>,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartitionInfo {
    pub number: u32,
    pub offset_bytes: u64,
    pub size_bytes: u64,
    pub type_guid: String,
    pub kind: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSlot {
    pub id: String,
    pub label: String,
    pub kind: SlotKind,
    pub status: SlotStatus,
    pub bus_summary: String,
    pub detail: String,
    pub part_title: String,
    pub part_subtitle: String,
    pub photo_keys: Vec<String>,
    pub drive_indices: Vec<usize>,
    pub note: Option<String>,
    pub rect: SlotRect,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RearPort {
    pub id: String,
    pub label: String,
    pub kind: PortKind,
    pub status: PortStatus,
    pub controller: String,
    pub summary: String,
    pub devices: Vec<ConnectedDevice>,
    pub photo_keys: Vec<String>,
    pub rect: SlotRect,
    pub extra_rects: Vec<SlotRect>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectedDevice {
    pub name: String,
    pub detail: String,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    #[serde(skip)]
    pub instance_id: String,
    pub manufacturer: String,
    pub model: String,
    pub serial: String,
    pub output_tech: Output,
    pub parent_gpu: String,
    pub is_igpu: bool,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAdapter {
    pub name: String,
    pub description: String,
    pub link_speed_mbps: u64,
    pub status: String,
    pub is_wifi: bool,
    pub mac: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbControllerGroup {
    pub name: String,
    pub kind: Controller,
    pub devices: Vec<UsbPeripheral>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbPeripheral {
    #[serde(skip)]
    pub header_slot_id: Option<String>,
    pub id: String,
    pub name: String,
    pub location: String,
    pub parent: String,
    pub photo_key: String,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareAlert {
    pub severity: Severity,
    pub code: String,
    pub title: String,
    pub detail: String,
    pub slot_id: Option<String>,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutMeta {
    pub board_key: String,
    pub source: Source,
    pub calibrated: bool,
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareChangeEvent {
    pub timestamp_ms: u64,
    pub kind: Change,
    pub category: String,
    pub summary: String,
    pub slot_id: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoAsset {
    pub status: PhotoStatus,
    pub url: Option<String>,
    pub source_url: Option<String>,
    #[serde(default)]
    pub product_url: Option<String>,
    pub width: u32,
    pub height: u32,
    pub manual: bool,
    pub crop: Option<SlotRect>,
    pub webview_url: Option<String>,
}

pub fn slug(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("-")
        .to_ascii_lowercase()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
