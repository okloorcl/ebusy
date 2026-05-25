# ebusy

Because life is too short for `"EBUSY: resource busy or locked"`.

`ebusy` is a modern local hardware peripheral CLI for observing, explaining,
freeing, and resetting development devices. The first production path focuses on
Linux serial, camera, and USB devices while keeping the crate buildable on
Windows and macOS.

## Commands

```text
ebusy list
ebusy list --json
ebusy info <device>
ebusy info <device> --json
ebusy free <device>
ebusy kill <device>
ebusy release <device>
ebusy reset <device>
ebusy watch
```

Examples:

```bash
ebusy list
ebusy info ttyACM0
ebusy free /dev/ttyUSB0
ebusy free ttyACM0 --dry-run
sudo ebusy reset ttyACM0
ebusy watch --interval 500ms
```

## Platform Contract

`ebusy` does not use a "write once, run anywhere" hardware layer. The CLI and
presentation code depend on one trait contract, while each operating system owns
its implementation file and can use the native APIs that make sense there.

```rust
pub trait PlatformBackend {
    fn normalize_device_path(&self, input: &str) -> PathBuf;
    fn list_devices(&self, include_all: bool) -> Result<Vec<Device>>;
    fn processes_holding(&self, path: &Path) -> Result<Vec<ProcessInfo>>;
    fn terminate_processes(&self, processes: &[ProcessInfo], timeout: Duration) -> Result<()>;
    fn reset_usb(&self, device: &Device) -> Result<()>;
}
```

Compile-time selection lives in `src/platform/mod.rs`:

```text
src/platform/
  mod.rs              trait contract and #[cfg] backend selection
  linux_impl.rs       /sys, /proc, signals, USBDEVFS_RESET
  macos_impl.rs       macOS backend boundary, ready for IOKit/proc_pidinfo
  windows_impl.rs     Windows backend boundary, ready for SetupAPI/Restart Manager
```

## Current Platform Matrix

| Feature | Linux | Windows/macOS |
| --- | --- | --- |
| Serial enumeration | `/sys/class/tty` | `serialport` backend |
| Video enumeration | `/sys/class/video4linux` | planned |
| USB name translation | VID/PID dictionary plus sysfs metadata | serial USB metadata |
| Busy process detection | `/proc/<pid>/fd` | macOS `lsof`, Windows Restart Manager |
| Interpreter context | `/proc/<pid>/cmdline` | macOS `ps`, Windows app metadata |
| Runtime display | `/proc` clock ticks | macOS `ps etimes`, Windows process FILETIME |
| `free` / `kill` / `release` | SIGTERM, then SIGKILL | macOS signals, Windows taskkill then TerminateProcess |
| USB reset | `USBDEVFS_RESET` ioctl | planned |
| `watch` | polling snapshots | polling snapshots |
| JSON output | `list --json`, `info --json` | `list --json`, `info --json` |

## Architecture

```text
src/
  cli.rs              clap command surface
  device.rs           common Device and ProcessInfo models
  platform/           OS-specific backend implementations
  resolver/           thin facade over PlatformBackend device calls
  inspector/          thin facade over PlatformBackend process calls
  translator.rs       VID:PID to human device names
  action.rs           thin facade over PlatformBackend actions
  output.rs           tables and detail rendering
  watch.rs            lightweight live peripheral monitor
```

## Linux Notes

`ebusy list` and `ebusy info` usually work as an unprivileged user. Process
inspection can be limited by `/proc` permissions, and `ebusy reset` normally
requires root or a udev rule granting access to `/dev/bus/usb/*`.

The Linux implementation intentionally reads `/sys` and `/proc` directly for a
fast startup path with minimal runtime dependencies.

## Development

```bash
cargo fmt
cargo check
cargo test
```

On Windows networks that block certificate revocation checks for Cargo, this
local workaround may be needed:

```powershell
$env:CARGO_HTTP_CHECK_REVOKE='false'
cargo check
```
