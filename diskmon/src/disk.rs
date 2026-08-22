use std::fs;
use std::process::Command;

pub struct Mount {
    pub device: String,
    pub fstype: String,
    pub target: String,
    pub total: u64,
    pub used: u64,
    pub avail: u64,
}

pub struct DiskIo {
    pub name: String,
    pub read_sectors: u64,
    pub write_sectors: u64,
    pub reads: u64,
    pub writes: u64,
}

impl Clone for DiskIo {
    fn clone(&self) -> Self {
        DiskIo {
            name: self.name.clone(),
            read_sectors: self.read_sectors,
            write_sectors: self.write_sectors,
            reads: self.reads,
            writes: self.writes,
        }
    }
}

pub const SECTOR_SIZE: u64 = 512;

pub fn read_mounts() -> Vec<Mount> {
    // df reports only real mounted filesystems (no pseudo-fs by default for
    // most types). Output columns: source, fstype, size, used, avail, pcent, target
    let output = match Command::new("df")
        .args(["-B1", "--output=source,fstype,size,used,avail,pcent,target"])
        .output()
    {
        Ok(o) => o,
        Err(_) => return Vec::new(),
    };
    let stdout = match String::from_utf8(output.stdout) {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let lines: Vec<&str> = stdout.lines().collect();
    let mut mounts = Vec::new();
    for line in lines.iter().skip(1) {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 7 {
            continue;
        }
        let total = parts[2].parse().unwrap_or(0);
        let used = parts[3].parse().unwrap_or(0);
        let avail = parts[4].parse().unwrap_or(0);
        mounts.push(Mount {
            device: parts[0].to_string(),
            fstype: parts[1].to_string(),
            target: parts[6].to_string(),
            total,
            used,
            avail,
        });
    }
    mounts
}

/// List block devices present under /sys/block.
pub fn read_block_devices() -> Vec<String> {
    let entries = match fs::read_dir("/sys/block") {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect()
}

/// Read the 11-field `/sys/block/<dev>/stat`.
pub fn read_disk_io(dev: &str) -> Option<DiskIo> {
    let path = format!("/sys/block/{}/stat", dev);
    let content = fs::read_to_string(&path).ok()?;
    let vals: Vec<u64> = content.split_whitespace().filter_map(|s| s.parse().ok()).collect();
    if vals.len() < 11 {
        return None;
    }
    Some(DiskIo {
        name: dev.to_string(),
        reads: vals[0],
        read_sectors: vals[2],
        writes: vals[4],
        write_sectors: vals[6],
    })
}

#[allow(dead_code)]
pub fn parse_df_line(line: &str) -> Option<Mount> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 7 {
        return None;
    }
    Some(Mount {
        device: parts[0].to_string(),
        fstype: parts[1].to_string(),
        target: parts[6].to_string(),
        total: parts[2].parse().ok()?,
        used: parts[3].parse().ok()?,
        avail: parts[4].parse().ok()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_df() {
        let line = "/dev/sda1 ext4 1000000000 500000000 500000000 50% /";
        let m = parse_df_line(line).unwrap();
        assert_eq!(m.device, "/dev/sda1");
        assert_eq!(m.fstype, "ext4");
        assert_eq!(m.total, 1_000_000_000);
        assert_eq!(m.used, 500_000_000);
        assert_eq!(m.avail, 500_000_000);
        assert_eq!(m.target, "/");
    }

    #[test]
    fn sector_rate_to_bytes() {
        assert_eq!(SECTOR_SIZE * 2, 1024);
    }

    #[test]
    fn mounts_nonempty() {
        let mounts = read_mounts();
        assert!(!mounts.is_empty(), "df should report at least one mount");
    }

    #[test]
    fn block_devices_readable() {
        // Either block devices exist or the API returns empty; must not panic.
        let devs = read_block_devices();
        let _ = devs;
    }
}
