# diskmon

Disk monitor with two views: filesystem usage and device I/O.

## Layout

- **Mounts** — every filesystem reported by `df -B1`, showing device, mount
  point, fstype, usage percent (color-coded: green < 70%, yellow < 90%,
  red otherwise), a usage bar, used/total, and free space.
- **Disk I/O** — per block device read/write throughput computed once per
  second from `/sys/block/<dev>/stat` (sectors × 512 bytes).

| Key | Action |
|-----|--------|
| `↑` / `↓` | select a device in the I/O view |
| `q` / `Esc` | quit |

## Build / install

```bash
cargo build --release            # binary: target/release/diskmon
cargo install --path .           # into ~/.cargo/bin
rustcli diskmon                  # via the workspace launcher
```

Reads `df` output and `/sys/block`; needs a TTY.
