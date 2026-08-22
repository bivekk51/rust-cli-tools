# netwatch

Live network monitor: per-interface throughput and an active connections table.

## Layout

- **Interfaces** — RX/TX rates for each non-loopback interface, computed
  from `/proc/net/dev` once per second.
- **Connections** — rows from `/proc/net/{tcp,tcp6,udp,udp6}` with local and
  remote addresses/ports, TCP state, and the owning PID (resolved by mapping
  each socket inode to a process via `/proc/<pid>/fd`).

| Key | Action |
|-----|--------|
| `↑` / `↓` | move selection |
| `/` | search (address, port, state, or pid); `Esc` clears |
| `f` | toggle an ESTABLISHED-only filter |
| `q` / `Esc` | quit |

IPv4 addresses are decoded from the little-endian hex in `/proc/net/*`; IPv6
is decoded as well.

## Build / install

```bash
cargo build --release            # binary: target/release/netwatch
cargo install --path .           # into ~/.cargo/bin
rustcli netwatch                 # via the workspace launcher
```

Requires a TTY.
