use crate::model::{Bus, Media, NetworkAdapter, Output, PartitionInfo, StorageDrive};
use std::{
    ffi::c_void,
    fs::{File, OpenOptions},
    mem::{offset_of, size_of, zeroed},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    ptr::{null, null_mut},
    sync::{OnceLock, mpsc::SyncSender},
};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation as di, Display as display, Properties as prop},
    NetworkManagement::{IpHelper as ip, WiFi as pci},
    Storage::{FileSystem as fs, IscsiDisc::IOCTL_SCSI_GET_ADDRESS},
    System::{
        IO::DeviceIoControl,
        Ioctl as io, Registry as reg,
        SystemInformation::{GetSystemFirmwareTable, RSMB},
    },
};

pub fn firmware() -> Vec<u8> {
    // SAFETY: The first call requests the length, the second supplies exactly that capacity.
    unsafe {
        let len = GetSystemFirmwareTable(RSMB, 0, null_mut(), 0);
        if !(8..=16_777_216).contains(&len) {
            return Vec::new();
        }
        let mut bytes = vec![0; len as usize];
        if GetSystemFirmwareTable(RSMB, 0, bytes.as_mut_ptr(), len) != len {
            return Vec::new();
        }
        bytes
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn open_https_url(url: &reqwest::Url) -> Result<(), String> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    if url.scheme() != "https" {
        return Err("Only HTTPS links can be opened.".into());
    }
    // SAFETY: Both UTF-16 buffers are terminated and live through the call. Optional parameters are null.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(url.as_str()).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err("Windows could not open the link in your default browser.".into());
    }
    Ok(())
}

fn decode(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|u| *u == 0).next().unwrap_or_default())
        .trim()
        .to_owned()
}

pub struct Device {
    pub manufacturer: String,
    pub problem: Option<u32>,
    pub id: String,
    pub parent: String,
    pub class: String,
    pub name: String,
    pub location: String,
    pub path: String,
    pub driver: String,
    pub driver_key: String,
    pub bus: Option<u32>,
    pub address: Option<u32>,
    pub speed: Option<u32>,
    pub max_speed: Option<u32>,
    pub width: Option<u32>,
    pub max_width: Option<u32>,
}

pub fn devices() -> Vec<Device> {
    let mut result = Vec::new();
    // SAFETY: Null filters enumerate all present classes. The returned list is released after enumeration.
    let list = unsafe {
        di::SetupDiGetClassDevsW(
            null(),
            null(),
            null_mut(),
            di::DIGCF_PRESENT | di::DIGCF_ALLCLASSES,
        )
    };
    if list == -1 {
        return result;
    }
    // SAFETY: SP_DEVINFO_DATA consists of integer fields. SetupAPI requires cbSize on input.
    let mut data: di::SP_DEVINFO_DATA = unsafe { zeroed() };
    data.cbSize = size_of::<di::SP_DEVINFO_DATA>() as u32;
    for index in 0..u32::MAX {
        // SAFETY: list is live and data is a correctly sized output structure.
        if unsafe { di::SetupDiEnumDeviceInfo(list, index, &mut data) } == 0 {
            break;
        }
        let property = |key: &prop::DEVPROPKEY| {
            let mut buffer = [0u8; 4096];
            let mut len = 0;
            let mut ty = 0;
            // SAFETY: list and data belong together, and buffer and both output words live through the call.
            if unsafe {
                di::SetupDiGetDevicePropertyW(
                    list,
                    &data,
                    key,
                    &mut ty,
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    &mut len,
                    0,
                )
            } == 0
            {
                return Vec::new();
            }
            buffer[..len as usize].to_vec()
        };
        let string = |key: &prop::DEVPROPKEY| {
            decode(
                &property(key)
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|b| u16::from_le_bytes([b[0], b[1]]))
                    .collect::<Vec<_>>(),
            )
        };
        let number = |key: &prop::DEVPROPKEY| match property(key).as_slice() {
            [n] => Some(u32::from(*n)),
            [a, b] => Some(u16::from_le_bytes([*a, *b]).into()),
            [a, b, c, d] => Some(u32::from_le_bytes([*a, *b, *c, *d])),
            _ => None,
        };
        let id = string(&prop::DEVPKEY_Device_InstanceId).to_ascii_uppercase();
        let class = string(&prop::DEVPKEY_Device_Class);
        if !id.starts_with("PCI")
            && !id.starts_with("USB")
            && !id.starts_with("DISPLAY")
            && !id.starts_with("HID\\")
            && !id.starts_with("HDAUDIO\\")
            && !id.starts_with("ACPI\\MSFT0101")
            && !matches!(
                class.as_str(),
                "DiskDrive"
                    | "SCSIAdapter"
                    | "Display"
                    | "Monitor"
                    | "Net"
                    | "USB"
                    | "MEDIA"
                    | "Media"
                    | "AudioEndpoint"
                    | "Battery"
                    | "SecurityDevices"
            )
        {
            continue;
        }
        let mut names = [
            &prop::DEVPKEY_Device_BusReportedDeviceDesc,
            &prop::DEVPKEY_Device_FriendlyName,
            &prop::DEVPKEY_Device_DeviceDesc,
        ];
        if !id.starts_with("USB") {
            names.rotate_left(1)
        }
        let name = names
            .iter()
            .map(|k| string(k))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
        let link = |key: &prop::DEVPROPKEY| {
            id.starts_with("PCI")
                .then(|| number(key))
                .flatten()
                .filter(|n| *n > 0 && *n <= 64)
        };
        result.push(Device {
            manufacturer: string(&prop::DEVPKEY_Device_Manufacturer),
            problem: number(&prop::DEVPKEY_Device_ProblemCode),
            parent: string(&prop::DEVPKEY_Device_Parent).to_ascii_uppercase(),
            name,
            location: string(&prop::DEVPKEY_Device_LocationInfo),
            path: string(&prop::DEVPKEY_Device_LocationPaths),
            driver: string(&prop::DEVPKEY_Device_DriverVersion),
            driver_key: string(&prop::DEVPKEY_Device_Driver),
            bus: number(&prop::DEVPKEY_Device_BusNumber),
            address: number(&prop::DEVPKEY_Device_Address),
            speed: link(&pci::DEVPKEY_PciDevice_CurrentLinkSpeed),
            max_speed: link(&pci::DEVPKEY_PciDevice_MaxLinkSpeed),
            width: link(&pci::DEVPKEY_PciDevice_CurrentLinkWidth),
            max_width: link(&pci::DEVPKEY_PciDevice_MaxLinkWidth),
            class,
            id,
        });
    }
    // SAFETY: list is still owned by this function and no device references escape it.
    unsafe { di::SetupDiDestroyDeviceInfoList(list) };
    result
}

pub fn gpu_details(d: &Device) -> (Option<u64>, String) {
    if d.driver_key.is_empty() {
        return (None, String::new());
    }
    let path = [
        "SYSTEM",
        "CurrentControlSet",
        "Control",
        "Class",
        &d.driver_key,
    ]
    .join(&char::from(92).to_string());
    let vram = registry(&path, "HardwareInformation.qwMemorySize")
        .try_into()
        .ok()
        .map(u64::from_le_bytes)
        .or_else(|| {
            registry(&path, "HardwareInformation.MemorySize")
                .try_into()
                .ok()
                .map(u32::from_le_bytes)
                .map(u64::from)
        })
        .filter(|n| *n > 0);
    let bios = registry(&path, "HardwareInformation.BiosString");
    let utf16 = bios
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u16::from_le_bytes(*b))
        .collect::<Vec<_>>();
    (vram, decode(&utf16))
}

pub fn registry(key: &str, value: &str) -> Vec<u8> {
    let mut bytes = vec![0; 8192];
    let mut len = bytes.len() as u32;
    // SAFETY: Both registry names are terminated and len describes the writable allocation.
    let status = unsafe {
        reg::RegGetValueW(
            reg::HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            reg::RRF_RT_ANY,
            null_mut(),
            bytes.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if status != 0 {
        return Vec::new();
    }
    bytes.truncate(len as usize);
    bytes
}

fn registry_text(key: &str, name: &str) -> String {
    decode(
        &registry(key, name)
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect::<Vec<_>>(),
    )
}

pub fn power_plan() -> String {
    let root = r"SYSTEM\CurrentControlSet\Control\Power\User\PowerSchemes";
    let id = registry_text(root, "ActivePowerScheme");
    if id.is_empty() {
        return id;
    }
    let name = registry_text(&format!(r"{root}\{id}"), "FriendlyName");
    if !name.starts_with('@') {
        return if name.is_empty() { id } else { name };
    }
    let mut parts = name.match_indices(',');
    let resource = parts.nth(1).map_or(name.as_str(), |(end, _)| &name[..end]);
    let mut result = [0u16; 512];
    // SAFETY: The resource reference is null-terminated and result holds the stated WCHAR count.
    if unsafe {
        windows_sys::Win32::UI::Shell::SHLoadIndirectString(
            wide(resource).as_ptr(),
            result.as_mut_ptr(),
            result.len() as u32,
            null(),
        )
    } == 0
    {
        return decode(&result);
    }
    name.splitn(3, ',').nth(2).map_or(id, str::to_owned)
}

pub fn power_status() -> crate::systems::PowerSystemInfo {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut power = crate::systems::PowerSystemInfo::default();
    let mut status = std::mem::MaybeUninit::<SYSTEM_POWER_STATUS>::uninit();
    // SAFETY: The output is writable and read only when Windows initialized the whole structure.
    let status = unsafe {
        if GetSystemPowerStatus(status.as_mut_ptr()) == 0 {
            return power;
        }
        status.assume_init()
    };
    power.ac_online = (status.ACLineStatus <= 1).then_some(status.ACLineStatus == 1);
    if status.BatteryFlag & 128 == 0 {
        power.battery_charging = status.BatteryFlag & 8 != 0;
        power.battery_percent =
            (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent);
        power.battery_runtime_mins =
            (status.BatteryLifeTime != u32::MAX).then_some(status.BatteryLifeTime / 60);
    }
    power
}

pub struct Traffic {
    pub index: u32,
    pub name: String,
    pub speed: u64,
    pub rx: u64,
    pub tx: u64,
}

pub fn traffic() -> Option<Traffic> {
    let mut table = null_mut();
    // SAFETY: The output pointer receives a Windows-owned variable-length table on success.
    if unsafe { ip::GetIfTable2(&mut table) } != 0 || table.is_null() {
        return None;
    }
    let mut primary = 0;
    // SAFETY: Only a local routing-table lookup. The output index is writable.
    unsafe { ip::GetBestInterface(u32::from_ne_bytes([192, 0, 2, 1]), &mut primary) };
    // SAFETY: The table owns NumEntries contiguous rows starting at its inline Table field.
    let rows = unsafe {
        std::slice::from_raw_parts(
            std::ptr::addr_of!((*table).Table).cast::<ip::MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        )
    };
    let best = rows
        .iter()
        .filter(|r| {
            r.OperStatus == 1
                && matches!(r.Type, 6 | 71)
                && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0
        })
        .max_by_key(|r| (r.InterfaceIndex == primary, r.TransmitLinkSpeed))
        .map(|r| Traffic {
            index: r.InterfaceIndex,
            name: decode(&r.Alias),
            speed: if r.TransmitLinkSpeed == u64::MAX {
                0
            } else {
                r.TransmitLinkSpeed / 1_000_000
            },
            rx: r.InOctets,
            tx: r.OutOctets,
        });
    // SAFETY: All selected fields are copied and no references to this allocation remain.
    unsafe { ip::FreeMibTable(table.cast()) };
    best
}

pub fn hwinfo(local: bool) -> Option<Vec<u8>> {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::{
            Diagnostics::Debug::ReadProcessMemory, Memory as mem, Threading::GetCurrentProcess,
        },
    };
    let name = wide(if local {
        r"Local\HWiNFO_SENS_SM2"
    } else {
        r"Global\HWiNFO_SENS_SM2"
    });
    // SAFETY: name is terminated. The mapping is read-only and the view retains its own reference.
    let view = unsafe {
        let handle = mem::OpenFileMappingW(mem::FILE_MAP_READ, 0, name.as_ptr());
        if handle.is_null() {
            return None;
        }
        let view = mem::MapViewOfFile(handle, mem::FILE_MAP_READ, 0, 0, 0);
        CloseHandle(handle);
        view
    };
    if view.Value.is_null() {
        return None;
    }
    // SAFETY: Query the live view, then copy only its first committed region into owned memory.
    // Windows handles concurrent external writes without borrowing the shared bytes as a Rust slice.
    unsafe {
        let mut info: mem::MEMORY_BASIC_INFORMATION = zeroed();
        let mut bytes = None;
        if mem::VirtualQuery(
            view.Value,
            &mut info,
            size_of::<mem::MEMORY_BASIC_INFORMATION>(),
        ) != 0
            && info.BaseAddress == view.Value
            && info.State == mem::MEM_COMMIT
            && (44..=16_777_216).contains(&info.RegionSize)
        {
            let mut data = vec![0u8; info.RegionSize];
            let mut read = 0;
            if ReadProcessMemory(
                GetCurrentProcess(),
                view.Value,
                data.as_mut_ptr().cast(),
                data.len(),
                &mut read,
            ) != 0
                && read == data.len()
            {
                bytes = Some(data);
            }
        }
        mem::UnmapViewOfFile(view);
        bytes
    }
}

pub fn active_outputs() -> Option<Vec<(String, Output)>> {
    use display as d;
    let (mut paths, mut modes) = (0, 0);
    // SAFETY: Both count pointers are writable, and only active paths are requested.
    if unsafe { d::GetDisplayConfigBufferSizes(d::QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) }
        != 0
    {
        return None;
    }
    // SAFETY: Both C structures contain only integers and unions of plain data, initially output-only.
    let (mut p, mut m) = unsafe {
        (
            vec![zeroed::<d::DISPLAYCONFIG_PATH_INFO>(); paths as usize],
            vec![zeroed::<d::DISPLAYCONFIG_MODE_INFO>(); modes as usize],
        )
    };
    // SAFETY: Capacities match the counts, and active-only queries require a null topology pointer.
    if unsafe {
        d::QueryDisplayConfig(
            d::QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            p.as_mut_ptr(),
            &mut modes,
            m.as_mut_ptr(),
            null_mut(),
        )
    } != 0
    {
        return None;
    }
    let mut out = Vec::new();
    for path in &p[..paths as usize] {
        let target = path.targetInfo;
        // SAFETY: The C target packet accepts zero initialization followed by its request header.
        let mut packet: d::DISPLAYCONFIG_TARGET_DEVICE_NAME = unsafe { zeroed() };
        packet.header = d::DISPLAYCONFIG_DEVICE_INFO_HEADER {
            r#type: d::DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
            size: size_of::<d::DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
            adapterId: target.adapterId,
            id: target.id,
        };
        // SAFETY: The first member of this matching repr(C) packet is its header.
        if unsafe { d::DisplayConfigGetDeviceInfo(&mut packet.header) } != 0 {
            return None;
        }
        let id = decode(&packet.monitorDevicePath)
            .to_ascii_uppercase()
            .trim_start_matches([char::from(92), '?'])
            .split('#')
            .take(3)
            .collect::<Vec<_>>()
            .join(&char::from(92).to_string());
        out.push((
            id,
            match target.outputTechnology {
                5 => Output::Hdmi,
                10 | 11 => Output::DisplayPort,
                18 => Output::UsbC,
                _ => Output::Other,
            },
        ));
    }
    Some(out)
}

fn open(path: &str) -> Option<File> {
    OpenOptions::new().read(true).access_mode(0).open(path).ok()
}
fn control(file: &File, code: u32, input: &[u8], capacity: usize) -> Vec<u8> {
    let mut bytes = vec![0; capacity];
    let mut len = 0;
    // SAFETY: The handle stays open, both buffers match the supplied lengths and the IOCTL is synchronous.
    if unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            code,
            input.as_ptr().cast(),
            input.len() as u32,
            bytes.as_mut_ptr().cast(),
            capacity as u32,
            &mut len,
            null_mut(),
        )
    } == 0
    {
        return Vec::new();
    }
    bytes.truncate(len as usize);
    bytes
}
fn word(b: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(offset..offset + 4)?.try_into().ok()?,
    ))
}
fn long(b: &[u8], offset: usize) -> u64 {
    b.get(offset..offset + 8)
        .and_then(|v| v.try_into().ok())
        .map(u64::from_le_bytes)
        .unwrap_or_default()
}
fn native_path(name: &str) -> String {
    let sep = char::from(92);
    format!("{sep}{sep}.{sep}{name}")
}
pub fn disk(dev: &Device) -> Option<(StorageDrive, Option<u8>)> {
    let mut paths = vec![0; 4096];
    // SAFETY: The disk GUID and terminated instance ID are valid and capacity is measured in UTF-16 units.
    if unsafe {
        di::CM_Get_Device_Interface_ListW(
            &io::GUID_DEVINTERFACE_DISK,
            wide(&dev.id).as_ptr(),
            paths.as_mut_ptr(),
            paths.len() as u32,
            0,
        )
    } != 0
    {
        return None;
    }
    let interface = open(&decode(&paths))?;
    let number = word(
        &control(&interface, io::IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], 12),
        4,
    )?;
    let file = open(&native_path(&format!("PhysicalDrive{number}")))?;
    let descriptor = control(&file, io::IOCTL_STORAGE_QUERY_PROPERTY, &[0; 12], 4096);
    let product = word(&descriptor, 16)
        .filter(|o| *o > 0)
        .and_then(|o| descriptor.get(o as usize..))
        .and_then(|b| b.split(|n| *n == 0).next())
        .map(|b| String::from_utf8_lossy(b).trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| dev.name.clone());
    let bus_type = match word(&descriptor, 28) {
        Some(17) => Bus::NVMe,
        Some(3 | 11) => Bus::Sata,
        Some(7) => Bus::Usb,
        _ => Bus::Other,
    };
    let mut seek = [0; 12];
    seek[0] = io::StorageDeviceSeekPenaltyProperty as u8;
    let media_type = match control(&file, io::IOCTL_STORAGE_QUERY_PROPERTY, &seek, 16).get(8) {
        Some(1) => Media::Hdd,
        Some(0) => Media::Ssd,
        _ if bus_type == Bus::NVMe => Media::Ssd,
        _ => Media::Unknown,
    };
    let port = control(&file, IOCTL_SCSI_GET_ADDRESS, &[], 8)
        .get(5)
        .copied();
    let size_bytes = long(
        &control(&file, io::IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], 1024),
        24,
    );
    let layout = control(&file, io::IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[], 256 * 1024);
    let mut partitions = Vec::new();
    let offset = offset_of!(io::DRIVE_LAYOUT_INFORMATION_EX, PartitionEntry);
    for entry in layout
        .get(offset..)
        .unwrap_or_default()
        .as_chunks::<{ size_of::<io::PARTITION_INFORMATION_EX>() }>()
        .0
        .iter()
        .take(word(&layout, 4).unwrap_or_default() as usize)
    {
        let size = long(entry, 16);
        if size == 0 {
            continue;
        }
        let guid = if word(entry, 0) == Some(1) {
            let g = &entry[offset_of!(io::PARTITION_INFORMATION_EX, Anonymous)..];
            format!(
                "{:08x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                word(g, 0).unwrap_or_default(),
                g[5],
                g[4],
                g[7],
                g[6],
                g[8],
                g[9],
                g[10],
                g[11],
                g[12],
                g[13],
                g[14],
                g[15]
            )
        } else {
            String::new()
        };
        partitions.push(PartitionInfo {
            number: word(entry, 24).unwrap_or_default(),
            offset_bytes: long(entry, 8),
            size_bytes: size,
            type_guid: guid,
            kind: String::new(),
        });
    }
    Some((
        StorageDrive {
            disk_number: number,
            model: product,
            bus_type,
            media_type,
            size_bytes,
            partitions,
            ..Default::default()
        },
        port,
    ))
}

pub struct Volume {
    pub letter: String,
    pub label: String,
    pub disk: u32,
    pub total: u64,
    pub free: u64,
}
pub fn volumes() -> Vec<Volume> {
    // SAFETY: This query takes no arguments.
    let mask = unsafe { fs::GetLogicalDrives() };
    let mut out = Vec::new();
    for n in 0..26 {
        if mask & (1 << n) == 0 {
            continue;
        }
        let letter = format!("{}:", char::from(b'A' + n));
        let root = wide(&format!("{letter}{}", char::from(92)));
        // SAFETY: root is a terminated absolute drive path.
        if !matches!(unsafe { fs::GetDriveTypeW(root.as_ptr()) }, 2 | 3) {
            continue;
        }
        let Some(file) = open(&native_path(&letter)) else {
            continue;
        };
        let extents = control(&file, fs::IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], 4096);
        let Some(disk) = word(&extents, 8) else {
            continue;
        };
        if word(&extents, 0) != Some(1) {
            continue;
        }
        let mut label = [0; 261];
        let (mut total, mut free) = (0, 0);
        // SAFETY: root is terminated, label matches its declared count and optional outputs may be null.
        unsafe {
            fs::GetVolumeInformationW(
                root.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                0,
            );
            if fs::GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), &mut total, &mut free) == 0
                || total == 0
            {
                continue;
            }
        }
        out.push(Volume {
            letter,
            label: decode(&label),
            disk,
            total,
            free,
        });
    }
    out
}

pub fn network(physical: &[String]) -> Vec<NetworkAdapter> {
    let mut size = 16384;
    let mut bytes = vec![0u64; size as usize / 8];
    for _ in 0..3 {
        let mut node = bytes.as_mut_ptr().cast::<ip::IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: The u64 allocation is aligned for the linked records, with size in bytes.
        let code = unsafe {
            ip::GetAdaptersAddresses(
                0,
                ip::GAA_FLAG_INCLUDE_ALL_INTERFACES,
                null(),
                node,
                &mut size,
            )
        };
        if code == 111 {
            bytes.resize((size as usize).div_ceil(8), 0);
            continue;
        }
        if code != 0 {
            break;
        }
        let mut adapters = Vec::new();
        while !node.is_null() {
            // SAFETY: GetAdaptersAddresses returned a linked list inside the live buffer.
            let adapter = unsafe { &*node };
            node = adapter.Next;
            if !matches!(adapter.IfType, 6 | 71) {
                continue;
            }
            let string = |p: *const u16| {
                if p.is_null() {
                    return String::new();
                }
                let mut len = 0;
                // SAFETY: FriendlyName and Description are terminated UTF-16 strings in the adapter buffer.
                unsafe {
                    while *p.add(len) != 0 {
                        len += 1
                    }
                    decode(std::slice::from_raw_parts(p, len))
                }
            };
            let description = string(adapter.Description);
            if !physical.iter().any(|p| p == &description) {
                continue;
            }
            let up = adapter.OperStatus == 1;
            let mac = adapter
                .PhysicalAddress
                .iter()
                .take(adapter.PhysicalAddressLength as usize)
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(":");
            adapters.push(NetworkAdapter {
                name: string(adapter.FriendlyName),
                description,
                link_speed_mbps: if up && adapter.TransmitLinkSpeed != u64::MAX {
                    adapter.TransmitLinkSpeed / 1_000_000
                } else {
                    0
                },
                status: if up { "up" } else { "down" }.into(),
                is_wifi: adapter.IfType == 71,
                mac,
            });
        }
        return adapters;
    }
    Vec::new()
}

static CHANGES: OnceLock<SyncSender<()>> = OnceLock::new();
extern "system" fn changed(
    _: di::HCMNOTIFICATION,
    _: *const c_void,
    _: di::CM_NOTIFY_ACTION,
    _: *const di::CM_NOTIFY_EVENT_DATA,
    _: u32,
) -> u32 {
    if let Some(tx) = CHANGES.get() {
        let _ = tx.try_send(());
    }
    0
}
pub struct Subscription(di::HCMNOTIFICATION);
impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: Only successful registrations create a Subscription and the callback never drops it.
        unsafe { di::CM_Unregister_Notification(self.0) };
    }
}
pub fn subscribe(tx: SyncSender<()>) -> Option<Subscription> {
    CHANGES.set(tx).ok()?;
    // SAFETY: The all-instances filter requires the unused union and reserved fields to be zero.
    let mut filter: di::CM_NOTIFY_FILTER = unsafe { zeroed() };
    filter.cbSize = size_of::<di::CM_NOTIFY_FILTER>() as u32;
    filter.FilterType = di::CM_NOTIFY_FILTER_TYPE_DEVICEINSTANCE;
    filter.Flags = di::CM_NOTIFY_FILTER_FLAG_ALL_DEVICE_INSTANCES;
    let mut token = null_mut();
    // SAFETY: The callback only uses static state, and token is writable storage for the registration.
    if unsafe { di::CM_Register_Notification(&filter, null(), Some(changed), &mut token) } == 0 {
        Some(Subscription(token))
    } else {
        None
    }
}
