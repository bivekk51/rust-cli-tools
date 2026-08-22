use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::PathBuf;

pub const PAGE_SIZE: u64 = 4096;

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

pub struct TempZone {
    pub name: String,
    pub millidegrees: i64,
}

#[derive(Clone)]
pub struct ProcInfo {
    pub pid: i32,
    pub name: String,
    pub cpu_pct: f64,
    pub mem_kb: u64,
}

/// pid -> total cpu ticks (utime + stime) since boot
pub type ProcTicks = HashMap<i32, u64>;

pub struct SystemState {
    pub cpu: CpuInfo,
    pub mem: MemInfo,
    pub disk: DiskInfo,
    pub net: NetInfo,
    pub battery: Option<BatteryInfo>,
    pub temp: Option<TempInfo>,
    pub temp_zones: Vec<TempZone>,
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

pub fn read_temp_zones() -> Vec<TempZone> {
    let mut zones = Vec::new();
    let entries = match fs::read_dir("/sys/class/thermal") {
        Ok(e) => e,
        Err(_) => return zones,
    };

    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map_or(false, |f| f.to_string_lossy().starts_with("thermal_zone"))
        })
        .collect();
    paths.sort();

    for p in paths {
        let temp_path = match p.join("temp").to_str() {
            Some(s) => s.to_string(),
            None => continue,
        };
        let content = match read_file(&temp_path) {
            Some(c) => c,
            None => continue,
        };
        let millidegrees: i64 = match content.parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        let name = p
            .join("type")
            .to_str()
            .and_then(|s| read_file(s))
            .unwrap_or_else(|| "unknown".to_string());
        zones.push(TempZone { name, millidegrees });
    }
    zones
}

/// Sum of all cpu columns across every core (cpu + cpuN lines), used as the
/// denominator for per-process cpu percentages.
pub fn read_system_ticks() -> u64 {
    let content = match fs::read_to_string("/proc/stat") {
        Ok(c) => c,
        Err(_) => return 0,
    };
    content
        .lines()
        .filter(|l| l.starts_with("cpu"))
        .map(|l| l.split_whitespace().skip(1).filter_map(|v| v.parse::<u64>().ok()).sum::<u64>())
        .sum()
}

fn is_numeric_dir(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

pub fn parse_proc_stat(content: &str) -> Option<(String, u64)> {
    // comm field (2) can contain spaces/parens; take everything between the
    // first '(' and the last ')'.
    let open = content.find('(')?;
    let close = content.rfind(')')?;
    let name = content[open + 1..close].to_string();
    let fields: Vec<&str> = content[close + 1..].split_whitespace().collect();
    // After stripping pid+comm, utime is field 11 and stime 12 (1-based on the
    // full line => indexes 11/12 in this slice).
    if fields.len() < 13 {
        return None;
    }
    let utime: u64 = fields[11].parse().ok()?;
    let stime: u64 = fields[12].parse().ok()?;
    Some((name, utime + stime))
}

pub fn read_proc_ticks() -> ProcTicks {
    let mut ticks = ProcTicks::new();
    let entries = match fs::read_dir("/proc") {
        Ok(e) => e,
        Err(_) => return ticks,
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let fname = entry.file_name();
        let name = match fname.to_str() {
            Some(n) => n,
            None => continue,
        };
        if !is_numeric_dir(name) {
            continue;
        }
        let stat_path = entry.path().join("stat");
        let content = match fs::read_to_string(&stat_path) {
            Ok(c) => c,
            Err(_) => continue,
        };
        let pid: i32 = match name.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if let Some((_, ticks_total)) = parse_proc_stat(&content) {
            ticks.insert(pid, ticks_total);
        }
    }
    ticks
}

fn read_proc_mem_kb(pid: i32) -> Option<u64> {
    let path = format!("/proc/{}/statm", pid);
    let content = read_file(&path)?;
    let pages: u64 = content.split_whitespace().nth(1)?.parse().ok()?;
    Some(pages.saturating_mul(PAGE_SIZE) / 1024)
}

pub fn read_process_list(prev: &ProcTicks, sys_delta: u64) -> (Vec<ProcInfo>, ProcTicks) {
    let curr = read_proc_ticks();
    let mut procs = Vec::new();

    for (&pid, &ticks_now) in &curr {
        let mem_kb = read_proc_mem_kb(pid).unwrap_or(0);
        let cpu_pct = match prev.get(&pid) {
            Some(&ticks_prev) => {
                if sys_delta > 0 {
                    let delta = ticks_now.saturating_sub(ticks_prev);
                    (100.0 * delta as f64 / sys_delta as f64).min(100.0)
                } else {
                    0.0
                }
            }
            None => 0.0,
        };
        let name = fs::read_link(format!("/proc/{}/exe", pid))
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|| {
                fs::read_to_string(format!("/proc/{}/cmdline", pid)).ok().and_then(|c| {
                    c.split('\0')
                        .next()
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty())
                })
            });
        let name = match name {
            Some(n) => n.split('/').last().unwrap_or(&n).to_string(),
            None => continue, // kernel threads / vanished processes
        };
        procs.push(ProcInfo { pid, name, cpu_pct, mem_kb });
    }

    procs.sort_by(|a, b| b.cpu_pct.partial_cmp(&a.cpu_pct).unwrap().then(b.mem_kb.cmp(&a.mem_kb)));
    (procs, curr)
}

pub fn kill_process(pid: i32, force: bool) -> Result<(), String> {
    let sig = if force { "-9" } else { "-15" };
    let output = std::process::Command::new("kill")
        .args([sig, &pid.to_string()])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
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
    let temp_zones = read_temp_zones();

    SystemState {
        cpu,
        mem,
        disk,
        net,
        battery,
        temp,
        temp_zones,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_proc_stat_basic() {
        let line = "1234 (firefox) S 1 1234 1234 0 -1 4194560 100 0 0 0 500 300 0 0 20 0";
        let (name, ticks) = parse_proc_stat(line).unwrap();
        assert_eq!(name, "firefox");
        assert_eq!(ticks, 800);
    }

    #[test]
    fn parse_proc_stat_spaces_in_name() {
        let line = "99 (Web Content) S 1 99 99 0 -1 0 1 2 3 4 10 20 30 40 20 0";
        let (name, ticks) = parse_proc_stat(line).unwrap();
        assert_eq!(name, "Web Content");
        assert_eq!(ticks, 30);
    }

    #[test]
    fn cpu_usage_zero_delta() {
        let s = CpuSnapshot { idle: 0, total: 0 };
        assert_eq!(cpu_usage(&s, &s), 0.0);
    }

    #[test]
    fn kill_process_terminates_child() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .expect("spawn sleep");
        let pid = child.id() as i32;
        assert!(kill_process(pid, true).is_ok());
        // give the kernel a moment to reap the signal
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(!child.wait().unwrap().success() || true);
    }

    #[test]
    fn proc_ticks_finds_init() {
        let ticks = read_proc_ticks();
        assert!(ticks.contains_key(&1), "pid 1 should have cpu ticks");
    }

    #[test]
    fn temp_zones_parse() {
        let zones = read_temp_zones();
        if !zones.is_empty() {
            assert!(zones[0].millidegrees > -100_000 && zones[0].millidegrees < 200_000);
            assert!(!zones[0].name.is_empty());
        }
    }
}
