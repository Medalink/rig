use crate::{
    model::{BoardHeader, HeaderKind, RigSnapshot, Severity, now_ms},
    scanner, win32,
};
use serde::Serialize;
use std::time::Instant;
use sysinfo::System;

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RigTelemetry {
    pub timestamp_ms: u64,
    cpu_usage_pct: f32,
    cpu_freq_mhz: u32,
    memory_used_bytes: u64,
    memory_total_bytes: u64,
    memory_used_pct: f32,
    uptime_secs: u64,
    gpu: Option<GpuTelemetry>,
    network: Option<NetworkTelemetry>,
    storage_used_bytes: u64,
    storage_total_bytes: u64,
    storage_drive_count: usize,
    warning_count: usize,
    sensors: Vec<SensorReading>,
    hottest_temp_c: Option<f32>,
    hottest_label: Option<String>,
    live_fan_count: usize,
    sensor_sources: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GpuTelemetry {
    name: String,
    temp_c: Option<f32>,
    util_pct: Option<u8>,
    mem_util_pct: Option<u8>,
    vram_used_bytes: Option<u64>,
    vram_total_bytes: Option<u64>,
    power_watts: Option<f32>,
    power_limit_watts: Option<f32>,
    fan_pct: Option<u8>,
    clock_mhz: Option<u32>,
    mem_clock_mhz: Option<u32>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct NetworkTelemetry {
    adapter_name: String,
    link_speed_mbps: u64,
    rx_bytes_per_sec: u64,
    tx_bytes_per_sec: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum SensorKind {
    Temperature,
    FanRpm,
    FanPct,
    Power,
    Voltage,
    Clock,
    Load,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SensorReading {
    #[serde(skip)]
    original_label: String,
    group: String,
    label: String,
    kind: SensorKind,
    value: f32,
    unit: String,
    source: &'static str,
    header_id: Option<String>,
}

const NVIDIA: &str = "NVIDIA NVML";
const HWINFO: &str = "HWiNFO64";

impl GpuTelemetry {
    async fn read() -> Option<Self> {
        let csv = scanner::nvidia("name,temperature.gpu,utilization.gpu,utilization.memory,memory.used,memory.total,power.draw,power.limit,fan.speed,clocks.current.graphics,clocks.current.memory").await?;
        let fields = csv
            .lines()
            .next()?
            .split(',')
            .map(str::trim)
            .collect::<Vec<_>>();
        let [
            name,
            temp,
            util,
            mem_util,
            used,
            total,
            power,
            limit,
            fan,
            clock,
            mem_clock,
        ] = fields.as_slice()
        else {
            return None;
        };
        let bytes = |v: &str| v.parse::<u64>().ok()?.checked_mul(1 << 20);
        let percent = |v: &str| v.parse::<u8>().ok().filter(|n| *n <= 100);
        let number = |v: &str| v.parse::<f32>().ok().filter(|n| n.is_finite());
        Some(Self {
            name: (*name).into(),
            temp_c: number(temp),
            util_pct: percent(util),
            mem_util_pct: percent(mem_util),
            vram_used_bytes: bytes(used),
            vram_total_bytes: bytes(total),
            power_watts: number(power),
            power_limit_watts: number(limit),
            fan_pct: percent(fan),
            clock_mhz: clock.parse().ok(),
            mem_clock_mhz: mem_clock.parse().ok(),
        })
    }

    fn sensors(&self, readings: &mut Vec<SensorReading>) {
        use SensorKind as K;
        for (label, kind, value, unit) in [
            ("GPU Core", K::Temperature, self.temp_c, "°C"),
            ("GPU Fan", K::FanPct, self.fan_pct.map(f32::from), "%"),
            ("GPU Power", K::Power, self.power_watts, "W"),
            (
                "GPU Core Clock",
                K::Clock,
                self.clock_mhz.map(|v| v as f32),
                "MHz",
            ),
            ("GPU Load", K::Load, self.util_pct.map(f32::from), "%"),
        ] {
            if let Some(value) = value {
                readings.push(SensorReading {
                    original_label: String::new(),
                    group: self.name.clone(),
                    label: label.into(),
                    kind,
                    value,
                    unit: unit.into(),
                    source: NVIDIA,
                    header_id: None,
                });
            }
        }
    }
}

fn word(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        data.get(offset..)?.first_chunk::<4>().copied()?,
    ))
}

fn section(data: &[u8], offset: usize, minimum: usize) -> Option<std::slice::ChunksExact<'_, u8>> {
    let start = word(data, offset)? as usize;
    let stride = word(data, offset + 4)? as usize;
    let count = word(data, offset + 8)? as usize;
    if start < 44 || stride < minimum || count > 16384 {
        return None;
    }
    Some(
        data.get(start..)?
            .get(..stride.checked_mul(count)?)?
            .chunks_exact(stride),
    )
}

fn text_field(data: &[u8]) -> String {
    String::from_utf8_lossy(data.split(|b| *b == 0).next().unwrap_or_default())
        .trim()
        .to_owned()
}

fn hwinfo(data: &[u8]) -> Option<Vec<SensorReading>> {
    if !matches!(word(data, 0)?, 0x53695748 | 0x48576953) || !matches!(word(data, 4)?, 1 | 2) {
        return None;
    }
    let groups = section(data, 20, 264)?
        .map(|g| {
            let custom = text_field(&g[136..264]);
            if custom.is_empty() {
                text_field(&g[8..136])
            } else {
                custom
            }
        })
        .collect::<Vec<_>>();
    let mut sensors = Vec::new();
    for r in section(data, 32, 292)? {
        use SensorKind as K;
        let unit = text_field(&r[268..284]);
        let kind = match word(r, 0)? {
            1 => K::Temperature,
            2 => K::Voltage,
            3 if unit == "%" => K::FanPct,
            3 => K::FanRpm,
            5 => K::Power,
            6 => K::Clock,
            7 => K::Load,
            _ => continue,
        };
        let Some(group) = groups.get(word(r, 4)? as usize) else {
            continue;
        };
        let value = f64::from_le_bytes(r[284..292].try_into().ok()?) as f32;
        if !value.is_finite() {
            continue;
        }
        let original_label = text_field(&r[12..140]);
        let custom = text_field(&r[140..268]);
        let label = if custom.is_empty() {
            original_label.clone()
        } else {
            custom
        };
        let unit = match kind {
            K::Temperature if !unit.ends_with('F') => "°C".into(),
            K::Temperature => "°F".into(),
            _ => unit,
        };
        sensors.push(SensorReading {
            original_label,
            group: group.clone(),
            label,
            kind,
            value,
            unit,
            source: HWINFO,
            header_id: None,
        });
    }
    (!sensors.is_empty()).then_some(sensors)
}

fn header_key(name: &str) -> String {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_uppercase()
        .replace("CHASSIS", "CHA")
        .replace("RADIATOR", "RAD")
        .replace("WATERPUMP", "WPUMP")
        .replace("SYSTEMFAN", "SYSFAN")
        .replace("CPUOPTIONAL", "CPUOPT")
        .replace("CPUOPTFAN", "CPUOPT")
}

impl SensorReading {
    fn header(&self, headers: &[BoardHeader]) -> Option<String> {
        if self.source != HWINFO
            || !matches!(self.kind, SensorKind::FanRpm | SensorKind::Temperature)
        {
            return None;
        }
        let key = header_key(&self.label);
        let original = header_key(&self.original_label);
        headers
            .iter()
            .find(|h| {
                let compatible = match h.kind {
                    HeaderKind::Fan | HeaderKind::Pump => self.kind == SensorKind::FanRpm,
                    HeaderKind::ThermalSensor => self.kind == SensorKind::Temperature,
                    _ => false,
                };
                if !compatible {
                    return false;
                }
                let designator = header_key(&h.designator);
                designator == key
                    || designator == original
                    || (designator == "TSENSOR" && (key == "TSENSOR1" || original == "TSENSOR1"))
            })
            .map(|h| h.id.clone())
    }
}

impl RigTelemetry {
    pub fn apply(mut self, s: &mut RigSnapshot) {
        self.storage_drive_count = s.storage.len();
        self.storage_used_bytes = s.storage.iter().filter_map(|d| d.used_bytes).sum();
        self.storage_total_bytes = s.storage.iter().map(|d| d.size_bytes).sum();
        self.warning_count = s
            .alerts
            .iter()
            .filter(|a| a.severity == Severity::Warning)
            .count();
        for r in &mut self.sensors {
            r.header_id = r.header(&s.board_headers);
        }
        let mut cooling = Vec::new();
        for h in &mut s.board_headers {
            if matches!(
                h.kind,
                HeaderKind::Fan | HeaderKind::Pump | HeaderKind::ThermalSensor
            ) {
                let reading = self
                    .sensors
                    .iter()
                    .find(|r| r.header_id.as_ref() == Some(&h.id));
                h.live_value = reading.map(|r| r.value);
                h.live_unit = reading.map(|r| r.unit.clone());
                cooling.push(h.clone());
            }
        }
        s.cooling.headers = cooling;
        s.cooling.rgb_headers = s
            .board_headers
            .iter()
            .filter(|h| h.kind == HeaderKind::Rgb)
            .cloned()
            .collect();
        s.systems.internal_headers.clone_from(&s.board_headers);
        s.systems.firmware.uptime_secs = self.uptime_secs;
        s.cooling.sensor_sources.clone_from(&self.sensor_sources);
        s.cooling.sensor_note = if !self.sensor_sources.iter().any(|src| src == HWINFO) {
            Some("Windows requires a driver for direct Super I/O fan readings. Rig automatically shows available header RPMs and CPU die temperatures when HWiNFO64 Shared Memory is active.".into())
        } else if !s.cooling.headers.is_empty()
            && !s.cooling.headers.iter().any(|h| h.live_value.is_some())
        {
            Some("HWiNFO64 is active, but no sensor labels match the motherboard headers.".into())
        } else {
            None
        };
        s.telemetry = self;
    }
}

pub struct TelemetrySampler {
    system: Option<System>,
    last: Instant,
    traffic: Option<win32::Traffic>,
}

impl TelemetrySampler {
    pub fn new() -> Self {
        let mut system = System::new().ok();
        if let Some(sys) = &mut system {
            sys.refresh_cpu_all();
        }
        Self {
            system,
            traffic: win32::traffic(),
            last: Instant::now(),
        }
    }

    fn network(&mut self) -> Option<NetworkTelemetry> {
        let prev = std::mem::replace(&mut self.traffic, win32::traffic());
        let elapsed = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        let now = self.traffic.as_ref()?;
        let (rx, tx) = prev
            .filter(|p| p.index == now.index && elapsed > 0.)
            .map_or((0, 0), |p| {
                let rate = |a: u64, b: u64| (a.saturating_sub(b) as f64 / elapsed) as u64;
                (rate(now.rx, p.rx), rate(now.tx, p.tx))
            });
        Some(NetworkTelemetry {
            adapter_name: now.name.clone(),
            link_speed_mbps: now.speed,
            rx_bytes_per_sec: rx,
            tx_bytes_per_sec: tx,
        })
    }

    pub async fn sample(&mut self, nvidia: bool) -> RigTelemetry {
        let gpu = if nvidia {
            GpuTelemetry::read().await
        } else {
            None
        };
        let wait = sysinfo::MINIMUM_CPU_UPDATE_INTERVAL.saturating_sub(self.last.elapsed());
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        let mut t = RigTelemetry {
            timestamp_ms: now_ms(),
            uptime_secs: System::uptime().unwrap_or_default(),
            network: self.network(),
            gpu,
            ..Default::default()
        };
        if let Some(system) = &mut self.system {
            system.refresh_cpu_all();
            system.refresh_memory();
            t.cpu_usage_pct = system.global_cpu_usage().clamp(0., 100.);
            let (sum, count) = system
                .cpus()
                .iter()
                .map(|c| c.frequency())
                .filter(|v| *v > 0)
                .fold((0u64, 0u64), |(sum, n), freq| (sum + freq, n + 1));
            t.cpu_freq_mhz = (sum / count.max(1)) as u32;
            t.memory_total_bytes = system.total_memory();
            t.memory_used_bytes = system.used_memory();
            t.memory_used_pct =
                100. * t.memory_used_bytes as f32 / t.memory_total_bytes.max(1) as f32;
        }
        if let Some(readings) = [false, true]
            .into_iter()
            .find_map(|local| hwinfo(&win32::hwinfo(local)?))
        {
            t.sensor_sources.push(HWINFO.into());
            t.sensors = readings;
        }
        if let Some(gpu) = &t.gpu {
            t.sensor_sources.push(NVIDIA.into());
            gpu.sensors(&mut t.sensors);
        }
        t.sensor_sources.push("Windows System".into());
        for r in &t.sensors {
            match r.kind {
                SensorKind::Temperature => {
                    let temp = if r.unit == "°F" {
                        (r.value - 32.) / 1.8
                    } else {
                        r.value
                    };
                    if t.hottest_temp_c.is_none_or(|max| temp > max) {
                        t.hottest_temp_c = Some(temp);
                        t.hottest_label = Some(r.label.clone());
                    }
                }
                SensorKind::FanRpm | SensorKind::FanPct => t.live_fan_count += 1,
                _ => (),
            }
        }
        t
    }
}
