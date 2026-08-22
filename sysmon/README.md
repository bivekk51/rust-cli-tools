# sysmon

A terminal system monitor with three views, switched with `Tab` or `1`/`2`/`3`.

## Views

**1 — System**
CPU usage, memory, disk, network throughput, temperature, and battery.

**2 — Processes (procman)**
Live process list with per-process CPU% and resident memory.

| Key | Action |
|-----|--------|
| `↑` / `↓` | move selection |
| `s` | cycle sort: cpu → mem → pid |
| `k` | send SIGTERM to selected process |
| `K` | send SIGKILL to selected process |

**3 — Temperatures (tempmon)**
Every zone under `/sys/class/thermal`, with a color-coded bar
(green < 50°C, yellow < 70°C, red otherwise).

## General

| Key | Action |
|-----|--------|
| `q` / `Esc` | quit |
| `Tab`, `1`/`2`/`3` | switch view |

## Build / install

```bash
cargo build --release            # binary: target/release/sysmon
cargo install --path .           # into ~/.cargo/bin
rustcli sysmon                   # via the workspace launcher
```

Reads `/proc` and `/sys/class/thermal`; needs a TTY.
