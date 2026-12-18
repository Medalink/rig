use crate::model::{BoardInfo, CpuInfo, MemorySlot, RigSnapshot, SlotKind, slug};
use crate::win32;
pub struct Socket {
    pub label: String,
    pub kind: SlotKind,
    pub used: bool,
    pub bus: Option<u32>,
    pub address: Option<u32>,
}

struct Record<'a> {
    bytes: &'a [u8],
    strings: &'a [u8],
}
impl Record<'_> {
    fn byte(&self, n: usize) -> u8 {
        self.bytes.get(n).copied().unwrap_or_default()
    }
    fn word(&self, n: usize) -> u32 {
        u16::from_le_bytes([self.byte(n), self.byte(n + 1)]).into()
    }
    fn dword(&self, n: usize) -> u32 {
        self.word(n) | (self.word(n + 2) << 16)
    }
    fn text(&self, n: usize) -> String {
        let Some(index) = self.byte(n).checked_sub(1) else {
            return String::new();
        };
        let s = self
            .strings
            .split(|b| *b == 0)
            .nth(index as usize)
            .unwrap_or_default();
        let value = String::from_utf8_lossy(s);
        match value.trim() {
            "To be filled by O.E.M." | "Default string" | "Unknown" | "Not Specified" => {
                String::new()
            }
            name => name.into(),
        }
    }
    fn socket(&self) -> Socket {
        let raw = self.text(4).to_ascii_uppercase();
        let label = if raw.contains("WIFI") || raw.contains("WI-FI") {
            raw
        } else {
            raw.split('(')
                .next()
                .unwrap_or_default()
                .trim()
                .replace("DIMM2", "DIMM.2")
        };
        let kind = if label.contains("WIFI") || label.contains("WI-FI") {
            SlotKind::Wifi
        } else if label.contains("DIMM.2") {
            SlotKind::Dimm2
        } else if label.contains("M.2") || label.starts_with("M2") {
            SlotKind::M2
        } else if label.contains("PCI") || (0xa5..=0xc6).contains(&self.byte(5)) {
            SlotKind::Pcie
        } else if label.contains("SATA") {
            SlotKind::Sata
        } else {
            SlotKind::Other
        };
        let address = self.byte(16);
        Socket {
            label,
            kind,
            used: self.byte(7) == 4,
            bus: (self.bytes.len() >= 17 && self.byte(15) != 255).then(|| u32::from(self.byte(15))),
            address: (self.bytes.len() >= 17 && address != 255)
                .then(|| (u32::from(address >> 3) << 16) | u32::from(address & 7)),
        }
    }
    fn memory(&self) -> MemorySlot {
        let capacity_bytes = match self.word(12) {
            0 | 0xffff => 0,
            0x7fff => u64::from(self.dword(28) & 0x7fff_ffff) << 20,
            n if n & 0x8000 != 0 => u64::from(n & 0x7fff) << 10,
            n => u64::from(n) << 20,
        };
        let speed = |offset, ext| match self.word(offset) {
            65535 => self.dword(ext),
            n => n,
        };
        let part_number = self.text(26);
        let mut manufacturer = self.text(23);
        if part_number.starts_with("F5-") || manufacturer.starts_with("G Skill") {
            manufacturer = "G.Skill".into()
        }
        let photo_key = if capacity_bytes > 0 {
            slug(&format!("{manufacturer} {part_number}"))
        } else {
            String::new()
        };
        let display_name = if part_number.starts_with("F5-6000J2636H48G") {
            "G.Skill Trident Z5 Neo RGB DDR5-6000 CL26".into()
        } else {
            format!("{manufacturer} {part_number}").trim().to_owned()
        };
        MemorySlot {
            display_name,
            locator: self.text(16),
            bank: self.text(17),
            populated: capacity_bytes > 0,
            manufacturer,
            part_number,
            capacity_bytes,
            speed_mt: speed(21, 84),
            configured_mt: speed(32, 88),
            photo_key,
        }
    }
}
pub fn read(s: &mut RigSnapshot) -> Vec<Socket> {
    let mut sockets = Vec::new();
    let raw = win32::firmware();
    let mut buf = raw.get(8..).unwrap_or_default();
    while buf.len() >= 4 {
        let len = buf[1] as usize;
        if len < 4 || len > buf.len() || buf[0] == 127 {
            break;
        }
        let Some(end) = buf[len..]
            .windows(2)
            .position(|w| w == [0, 0])
            .map(|n| len + n)
        else {
            break;
        };
        let r = Record {
            bytes: &buf[..len],
            strings: &buf[len..end],
        };
        match buf[0] {
            0 => {
                s.board.bios_vendor = r.text(4);
                s.board.bios_version = r.text(5);
                s.board.bios_date = r.text(8);
            }
            2 if s.board.product.is_empty() || r.byte(13) == 10 => {
                s.board.manufacturer = r.text(4);
                s.board.product = r.text(5);
                s.board.version = r.text(6);
                s.board.serial = r.text(7);
            }
            4 if r.byte(24) & 64 != 0 || !r.text(16).is_empty() => {
                let count = |n, ext| match r.byte(n) {
                    255 => r.word(ext),
                    v => v.into(),
                };
                let name = r.text(16);
                s.cpu = CpuInfo {
                    socket: r.text(4),
                    cores: s.cpu.cores + count(35, 42),
                    threads: s.cpu.threads + count(37, 46),
                    max_mhz: r.word(20),
                    photo_key: slug(&name),
                    name,
                };
            }
            9 => sockets.push(r.socket()),
            17 => s.memory.slots.push(r.memory()),
            _ => (),
        }
        buf = &buf[end + 2..];
    }
    let memory = &mut s.memory;
    memory.total_slots = memory.slots.len() as u32;
    memory.total_bytes = memory.slots.iter().map(|m| m.capacity_bytes).sum();
    if (memory.slots.is_empty() || s.cpu.name.is_empty())
        && let Ok(mut system) = sysinfo::System::new()
    {
        system.refresh_memory();
        system.refresh_cpu_all();
        if memory.total_bytes == 0 {
            memory.total_bytes = system.total_memory()
        }
        if s.cpu.name.is_empty() {
            s.cpu.name = system
                .cpus()
                .first()
                .map(|v| v.brand().to_owned())
                .unwrap_or_default();
            s.cpu.photo_key = slug(&s.cpu.name);
            s.cpu.threads = system.cpus().len() as u32;
            s.cpu.cores = sysinfo::System::physical_core_count().unwrap_or_default() as u32;
        }
    }
    if memory.slots.len() == 4
        && memory
            .slots
            .iter()
            .all(|m| matches!(m.locator.as_str(), "DIMM 0" | "DIMM 1"))
        && (s.board.verified()
            || memory.slots[0].bank.contains("CHANNEL A")
                && memory.slots[2].bank.contains("CHANNEL B"))
    {
        for (m, id) in memory.slots.iter_mut().zip(["A1", "A2", "B1", "B2"]) {
            m.locator = id.into()
        }
    }
    let board = &mut s.board;
    let product = board.product.to_ascii_uppercase();
    board.form_factor_guess = if board.verified() || product.contains("E-ATX") {
        "E-ATX"
    } else if product.contains("ITX") || product.contains("-I ") {
        "ITX"
    } else if product.contains("MATX") || product.contains("M-") || product.contains("M ") {
        "mATX"
    } else {
        "ATX"
    }
    .into();
    board.photo_key = slug(&format!("{} {}", board.manufacturer, board.product));
    if !board.photo_key.is_empty() {
        board.rear_io_photo_key = format!("{}-rear-io", board.photo_key)
    }
    sockets
}
impl BoardInfo {
    pub fn verified(&self) -> bool {
        self.product
            .eq_ignore_ascii_case("ROG CROSSHAIR X870E EXTREME")
            && self.manufacturer.to_ascii_uppercase().contains("ASUS")
    }
}
