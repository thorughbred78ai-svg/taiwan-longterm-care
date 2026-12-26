# Build / 建置

Creator: HHHuang. License: MIT.

```bash
cargo test --locked
cargo build --release --locked
./target/release/taiwan-longterm-care   # http://127.0.0.1:8933
```

- Rust stable, edition 2021. Dependencies pinned in `Cargo.lock`.
- mimalloc is on by default; build without it with
  `cargo build --release --no-default-features`.
- Runtime system dependency: `curl` for upstream HTTPS fetching.
- Reproducible-ish build: same toolchain + `--locked` + committed
  `Cargo.lock`. Release profile: opt-level 3, fat LTO, stripped.
- systemd socket activation examples in `systemd/` (idle-exit 600s;
  `IDLE_TIMEOUT_SECS=0` disables, `PORT` overrides the direct-bind port).
