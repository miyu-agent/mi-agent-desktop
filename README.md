# litemiyu-desktop

Native Rust GPU desktop client for **LiteMiyu (御剑)**, built on [Rune](https://github.com/anomalyco/rune) and connected exclusively via the public `litemiyu acp` (ACP v1 + `_litemiyu/*` extensions) stdio JSON-RPC protocol.

## Run

```bash
cargo run
```

Override the `litemiyu` executable path via `LITEMIYU_BIN`:

```bash
LITEMIYU_BIN=/path/to/litemiyu cargo run
```

## Headless UI Snapshots & Verification

```bash
cargo build
./target/debug/litemiyu-desktop --snap home.png --scene home
./target/debug/litemiyu-desktop --snap chat.png --scene chat
./target/debug/litemiyu-desktop --snap drawer.png --scene drawer
./target/debug/litemiyu-desktop --snap agents.png --scene agents
./target/debug/litemiyu-desktop --snap light.png --scene light
```

## Checks

```bash
cargo clippy --all-targets -- -D warnings
cargo test
```
