# fast

Internet speed test for the terminal. Downloads a file over HTTPS for ~10
seconds using several parallel connections and reports throughput with a
live sparkline of the measured samples.

## Usage

```bash
fast            # run the test
```

- Runs for a fixed 10-second window (5 parallel connections).
- Draws a sparkline of sampled speeds and tracks the peak.
- Press `q` or `Esc` to quit early.

## Build / install

```bash
cargo build --release            # binary: target/release/fast
cargo install --path .           # into ~/.cargo/bin
rustcli fast                     # via the workspace launcher
```

Requires network access and a TTY.
