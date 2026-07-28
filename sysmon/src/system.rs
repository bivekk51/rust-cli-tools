use std::fs;
use std::io::Read;

pub struct CpuSnapshot {
    pub idle: u64,
    pub total: u64,
}

pub struct CpuInfo {
    pub usage: f64,
}

pub struct MemInfo {
    pub total_kb: u64,
    pub available_kb: u64,
}

pub struct DiskInfo {
    pub total: u64,
    pub available: u64,
}

pub struct NetInfo {
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

pub struct BatteryInfo {
    pub capacity: u8,
    pub charging: bool,
}

pub struct TempInfo {
    pub millidegrees: i64,
}

pub struct SystemState {
    pub cpu: CpuInfo,
    pub mem: MemInfo,
    pub disk: DiskInfo,
    pub net: NetInfo,
    pub battery: Option<BatteryInfo>,
    pub temp: Option<TempInfo>,
}

fn read_file(path: &str) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let mut s = String::new();
    f.read_to_string(&mut s).ok()?;
    Some(s.trim().to_string())
}

pub fn read_cpu_snapshot() -> CpuSnapshot {
    let content = match fs::read_to_string("/proc/stat") {
        Ok(c) => c,
        Err(_) => return CpuSnapshot { idle: 0, total: 0 },
    };

    let first_line = match content.lines().next() {
        Some(l) => l,
        None => return CpuSnapshot { idle: 0, total: 0 },
    };
    let parts: Vec<&str> = first_line.split_whitespace().collect();
    if parts.len() < 5 {
        return CpuSnapshot { idle: 0, total: 0 };
    }

    let values: Vec<u64> = parts.iter().skip(1).filter_map(|s| s.parse().ok()).collect();
    if values.len() < 4 {
        return CpuSnapshot { idle: 0, total: 0 };
    }

    let idle = values[3];
    let total: u64 = values.iter().sum();
    CpuSnapshot { idle, total }
}

pub fn cpu_usage(prev: &CpuSnapshot, curr: &CpuSnapshot) -> f64 {
    let total_delta = curr.total.saturating_sub(prev.total);
    if total_delta == 0 {
        return 0.0;
    }
    let idle_delta = curr.idle.saturating_sub(prev.idle);
    100.0 * (1.0 - idle_delta as f64 / total_delta as f64)
}

pub fn read_mem_info() -> MemInfo {
    let content = match fs::read_to_string("/proc/meminfo") {
        Ok(c) => c,
        Err(_) => return MemInfo { total_kb: 0, available_kb: 0 },
    };

    let mut total_kb = 0u64;
    let mut available_kb = 0u64;

    for line in content.lines() {
        let mut parts = line.splitn(2, ':');
        let key = match parts.next() {
            Some(k) => k.trim(),
            None => continue,
        };
        let val = match parts.next() {
            Some(v) => v.trim(),
            None => continue,
        };
        let num: u64 = match val.split_whitespace().next() {
            Some(n) => match n.parse() {
                Ok(v) => v,
                Err(_) => continue,
            },
            None => continue,
        };
        match key {
            "MemTotal" => total_kb = num,
            "MemAvailable" => available_kb = num,
            _ => {}
        }
    }

    MemInfo { total_kb, available_kb }
}

pub fn read_disk_info() -> DiskInfo {
    let output = match std::process::Command::new("df")
        .arg("-B1")
        .arg("/")
        .output()
    {
        Ok(o) => o,
        Err(_) => return DiskInfo { total: 0, available: 0 },
    };
    let stdout = match String::from_utf8(output.stdout) {
        Ok(s) => s,
        Err(_) => return DiskInfo { total: 0, available: 0 },
    };
    let lines: Vec<&str> = stdout.lines().collect();
    if lines.len() < 2 {
        return DiskInfo { total: 0, available: 0 };
    }
    let parts: Vec<&str> = lines[1].split_whitespace().collect();
    if parts.len() < 4 {
        return DiskInfo { total: 0, available: 0 };
    }
    let total = parts[1].parse().unwrap_or(0);
    let available = parts[3].parse().unwrap_or(0);
    DiskInfo { total, available }
}

pub fn read_net_info() -> NetInfo {
    let content = match fs::read_to_string("/proc/net/dev") {
        Ok(c) => c,
        Err(_) => return NetInfo { rx_bytes: 0, tx_bytes: 0 },
    };

    let mut rx: u64 = 0;
    let mut tx: u64 = 0;

    for line in content.lines().skip(2) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let parts: Vec<&str> = line.splitn(2, ':').collect();
        if parts.len() != 2 {
            continue;
        }

        let iface = parts[0].trim();
        if iface == "lo" {
            continue;
        }

        let vals: Vec<u64> = parts[1]
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();

        if vals.len() >= 10 {
            rx = rx.saturating_add(vals[0]);
            tx = tx.saturating_add(vals[8]);
        }
    }

    NetInfo { rx_bytes: rx, tx_bytes: tx }
}

pub fn read_battery_info() -> Option<BatteryInfo> {
    let base = "/sys/class/power_supply/BAT0";

    let capacity_str = read_file(&format!("{}/capacity", base))?;
    let capacity: u8 = capacity_str.parse().ok()?;

    let status = read_file(&format!("{}/status", base)).unwrap_or_default();
    let charging = status.to_lowercase() == "charging";

    Some(BatteryInfo {
        capacity,
        charging,
    })
}

pub fn read_temp_info() -> Option<TempInfo> {
    let content = read_file("/sys/class/thermal/thermal_zone0/temp")?;
    let millidegrees: i64 = content.parse().ok()?;
    Some(TempInfo { millidegrees })
}

pub fn gather(prev_cpu: &CpuSnapshot) -> SystemState {
    let curr_snap = read_cpu_snapshot();
    let cpu = CpuInfo {
        usage: cpu_usage(prev_cpu, &curr_snap),
    };
    let mem = read_mem_info();
    let disk = read_disk_info();
    let net = read_net_info();
    let battery = read_battery_info();
    let temp = read_temp_info();

    SystemState {
        cpu,
        mem,
        disk,
        net,
        battery,
        temp,
    }
}
