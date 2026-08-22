use std::collections::HashMap;
use std::fs;

pub const TCP_STATE: &[(&str, &str)] = &[
    ("01", "ESTABLISHED"),
    ("02", "SYN_SENT"),
    ("03", "SYN_RECV"),
    ("04", "FIN_WAIT1"),
    ("05", "FIN_WAIT2"),
    ("06", "TIME_WAIT"),
    ("07", "CLOSE"),
    ("08", "CLOSE_WAIT"),
    ("09", "LAST_ACK"),
    ("0A", "LISTEN"),
    ("0B", "CLOSING"),
    ("0C", "NEW_SYN_RECV"),
    ("0D", "SYN_RECV"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub proto: &'static str,
    pub local_addr: String,
    pub local_port: u16,
    pub remote_addr: String,
    pub remote_port: u16,
    pub state: String,
    pub inode: u64,
    pub pid: Option<i32>,
}

#[derive(Clone, Default)]
pub struct IfaceStat {
    pub name: String,
    pub rx_bytes: u64,
    pub rx_packets: u64,
    pub tx_bytes: u64,
    pub tx_packets: u64,
}

/// Parse a /proc/net address field like "0100007F:1F90" (IPv4, little-endian).
pub fn parse_sock_addr(field: &str) -> (String, u16) {
    let mut parts = field.split(':');
    let addr_hex = match parts.next() {
        Some(a) => a,
        None => return ("?".to_string(), 0),
    };
    let port_hex = match parts.next() {
        Some(p) => p,
        None => return ("?".to_string(), 0),
    };
    let port = u16::from_str_radix(port_hex, 16).unwrap_or(0);

    if addr_hex.len() == 8 {
        let mut bytes = [0u8; 4];
        for i in 0..4 {
            let b = u8::from_str_radix(&addr_hex[i * 2..i * 2 + 2], 16).unwrap_or(0);
            bytes[3 - i] = b; // little-endian
        }
        (format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]), port)
    } else if addr_hex.len() == 32 {
        // IPv6: 4 groups of 8 hex = 16 bytes, also little-endian per 4-byte word
        let mut out = String::new();
        for w in 0..4 {
            let word = &addr_hex[w * 8..w * 8 + 8];
            for b in (0..8).step_by(2).rev() {
                let v = u8::from_str_radix(&word[b..b + 2], 16).unwrap_or(0);
                out.push_str(&format!("{:02x}", v));
                out.push(':');
            }
        }
        out.pop();
        (out, port)
    } else {
        ("?".to_string(), port)
    }
}

fn read_inode_pid_map() -> HashMap<u64, i32> {
    let mut map = HashMap::new();
    let proc = match fs::read_dir("/proc") {
        Ok(d) => d,
        Err(_) => return map,
    };
    for entry in proc.filter_map(|e| e.ok()) {
        let fname = entry.file_name();
        let pid_str = match fname.to_str() {
            Some(s) => s,
            None => continue,
        };
        if pid_str.is_empty() || !pid_str.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let pid: i32 = match pid_str.parse() {
            Ok(p) => p,
            Err(_) => continue,
        };
        let fd_dir = entry.path().join("fd");
        let fds = match fs::read_dir(&fd_dir) {
            Ok(d) => d,
            Err(_) => continue,
        };
        for fd in fds.filter_map(|e| e.ok()) {
            let target = match fs::read_link(fd.path()) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let ts = target.to_string_lossy();
            if let Some(rest) = ts.strip_prefix("socket:[") {
                if let Some(num) = rest.strip_suffix(']') {
                    if let Ok(inode) = num.parse::<u64>() {
                        map.insert(inode, pid);
                    }
                }
            }
        }
    }
    map
}

fn parse_sock_table(path: &str, proto: &'static str, inode_map: &HashMap<u64, i32>) -> Vec<Connection> {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let mut conns = Vec::new();
    for line in content.lines().skip(1) {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() < 10 {
            continue;
        }
        let (local_addr, local_port) = parse_sock_addr(cols[1]);
        let (remote_addr, remote_port) = parse_sock_addr(cols[2]);
        let state = TCP_STATE
            .iter()
            .find(|(code, _)| *code == cols[3])
            .map(|(_, name)| (*name).to_string())
            .unwrap_or_else(|| cols[3].to_string());
        let inode = cols[9].parse::<u64>().unwrap_or(0);
        let pid = inode_map.get(&inode).copied();
        conns.push(Connection {
            proto,
            local_addr,
            local_port,
            remote_addr,
            remote_port,
            state,
            inode,
            pid,
        });
    }
    conns
}

pub fn read_connections() -> Vec<Connection> {
    let inode_map = read_inode_pid_map();
    let mut all = Vec::new();
    for (path, proto) in [
        ("/proc/net/tcp", "tcp"),
        ("/proc/net/tcp6", "tcp6"),
        ("/proc/net/udp", "udp"),
        ("/proc/net/udp6", "udp6"),
    ] {
        all.extend(parse_sock_table(path, proto, &inode_map));
    }
    all
}

/// Read /proc/net/dev. Loopback and virtual devices are excluded in `active`.
pub fn read_iface_stats() -> Vec<IfaceStat> {
    let content = match fs::read_to_string("/proc/net/dev") {
        Ok(c) => c,
        Err(_) => return Vec::new(),
    };
    let mut stats = Vec::new();
    for line in content.lines().skip(2) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.splitn(2, ':').collect();
        if parts.len() != 2 {
            continue;
        }
        let name = parts[0].trim().to_string();
        let v: Vec<u64> = parts[1]
            .split_whitespace()
            .filter_map(|s| s.parse().ok())
            .collect();
        if v.len() < 9 {
            continue;
        }
        stats.push(IfaceStat {
            name,
            rx_bytes: v[0],
            rx_packets: v[1],
            tx_bytes: v[8],
            tx_packets: v[9],
        });
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ipv4_loopback() {
        let (addr, port) = parse_sock_addr("0100007F:1F90");
        assert_eq!(addr, "127.0.0.1");
        assert_eq!(port, 8080);
    }

    #[test]
    fn parse_ipv4_google_dns() {
        let (addr, port) = parse_sock_addr("08080808:0050");
        assert_eq!(addr, "8.8.8.8");
        assert_eq!(port, 80);
    }

    #[test]
    fn tcp_state_lookup() {
        assert_eq!(TCP_STATE.iter().find(|(c, _)| *c == "01").unwrap().1, "ESTABLISHED");
        assert_eq!(TCP_STATE.iter().find(|(c, _)| *c == "0A").unwrap().1, "LISTEN");
    }

    #[test]
    fn read_iface_stats_nonempty() {
        let stats = read_iface_stats();
        assert!(!stats.is_empty(), "/proc/net/dev should have interfaces");
        assert!(stats.iter().any(|s| s.name == "lo" || !s.name.is_empty()));
    }
}
