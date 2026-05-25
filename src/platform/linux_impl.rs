use super::PlatformBackend;
use crate::device::{Device, DeviceKind, ProcessInfo};
use crate::translator::translate_usb;
use anyhow::{Context, Result, anyhow};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const USBDEVFS_RESET: libc::c_ulong = 21780;
const CLK_TCK: u64 = 100;

#[derive(Debug, Default, Clone, Copy)]
pub struct LinuxPlatform;

impl PlatformBackend for LinuxPlatform {
    fn normalize_device_path(&self, input: &str) -> PathBuf {
        let path = Path::new(input);
        if path.is_absolute() || input.contains('/') {
            path.to_path_buf()
        } else {
            PathBuf::from("/dev").join(input)
        }
    }

    fn list_devices(&self, include_all: bool) -> Result<Vec<Device>> {
        let mut devices = BTreeMap::new();

        for device in serial_devices()? {
            devices.insert(device.node.clone(), device);
        }

        for device in video_devices()? {
            devices.entry(device.node.clone()).or_insert(device);
        }

        if include_all {
            for device in raw_usb_devices()? {
                devices.entry(device.node.clone()).or_insert(device);
            }
        }

        Ok(devices.into_values().collect())
    }

    fn processes_holding(&self, path: &Path) -> Result<Vec<ProcessInfo>> {
        processes_holding_linux(path)
    }

    fn terminate_processes(&self, processes: &[ProcessInfo], timeout: Duration) -> Result<()> {
        for process in processes {
            unsafe {
                libc::kill(process.pid, libc::SIGTERM);
            }
        }

        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if processes
                .iter()
                .all(|process| !is_process_alive(process.pid))
            {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }

        for process in processes {
            if is_process_alive(process.pid) {
                unsafe {
                    libc::kill(process.pid, libc::SIGKILL);
                }
            }
        }

        Ok(())
    }

    fn reset_usb(&self, device: &Device) -> Result<()> {
        let usb_path = device
            .usb_bus_path
            .as_ref()
            .or_else(|| device.sysfs_path.as_ref())
            .and_then(|path| find_usb_dev_file(path))
            .ok_or_else(|| {
                anyhow!(
                    "could not locate /dev/bus/usb node for {}",
                    device.node.display()
                )
            })?;

        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&usb_path)
            .with_context(|| format!("open {} for USB reset", usb_path.display()))?;

        let rc = unsafe { libc::ioctl(file.as_raw_fd(), USBDEVFS_RESET, 0) };
        if rc == -1 {
            return Err(std::io::Error::last_os_error())
                .with_context(|| format!("USBDEVFS_RESET failed for {}", usb_path.display()));
        }

        Ok(())
    }
}

fn is_process_alive(pid: i32) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

fn serial_devices() -> Result<Vec<Device>> {
    let mut devices = Vec::new();

    for entry in fs::read_dir("/sys/class/tty").context("read /sys/class/tty")? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !is_interesting_tty(&name) {
            continue;
        }

        let node = PathBuf::from("/dev").join(&name);
        if !node.exists() {
            continue;
        }

        let sysfs_path = fs::canonicalize(entry.path()).ok();
        let usb_dir = sysfs_path.as_deref().and_then(find_usb_sysfs_dir);
        let (vid, pid, manufacturer, product) = usb_metadata(usb_dir.as_deref());
        let driver = sysfs_path.as_deref().and_then(read_driver_name);
        let display_name = translate_usb(
            vid.as_deref(),
            pid.as_deref(),
            manufacturer.as_deref(),
            product.as_deref(),
        );

        devices.push(Device {
            node,
            kind: DeviceKind::Serial,
            name: display_name,
            vendor_id: vid,
            product_id: pid,
            manufacturer,
            product,
            driver,
            sysfs_path,
            usb_bus_path: usb_dir,
        });
    }

    devices.sort_by(|a, b| a.node.cmp(&b.node));
    Ok(devices)
}

fn video_devices() -> Result<Vec<Device>> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/class/video4linux") else {
        return Ok(devices);
    };

    for entry in entries {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("video") {
            continue;
        }

        let node = PathBuf::from("/dev").join(&name);
        if !node.exists() {
            continue;
        }

        let sysfs_path = fs::canonicalize(entry.path()).ok();
        let usb_dir = sysfs_path.as_deref().and_then(find_usb_sysfs_dir);
        let (vid, pid, manufacturer, product) = usb_metadata(usb_dir.as_deref());
        let fallback_name =
            read_trimmed(entry.path().join("name")).unwrap_or_else(|| "Video Device".into());
        let translated = translate_usb(
            vid.as_deref(),
            pid.as_deref(),
            manufacturer.as_deref(),
            product.as_deref(),
        );
        let name = if translated == "Unknown USB Device" {
            fallback_name
        } else {
            translated
        };

        devices.push(Device {
            node,
            kind: DeviceKind::Video,
            name,
            vendor_id: vid,
            product_id: pid,
            manufacturer,
            product,
            driver: sysfs_path.as_deref().and_then(read_driver_name),
            sysfs_path,
            usb_bus_path: usb_dir,
        });
    }

    devices.sort_by(|a, b| a.node.cmp(&b.node));
    Ok(devices)
}

fn raw_usb_devices() -> Result<Vec<Device>> {
    let mut devices = Vec::new();
    let Ok(entries) = fs::read_dir("/sys/bus/usb/devices") else {
        return Ok(devices);
    };

    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        let Some(vid) = read_trimmed(path.join("idVendor")) else {
            continue;
        };
        let Some(pid) = read_trimmed(path.join("idProduct")) else {
            continue;
        };
        let Some(dev_file) = find_usb_dev_file(&path) else {
            continue;
        };

        let manufacturer = read_trimmed(path.join("manufacturer"));
        let product = read_trimmed(path.join("product"));
        let name = translate_usb(
            Some(&vid),
            Some(&pid),
            manufacturer.as_deref(),
            product.as_deref(),
        );

        devices.push(Device {
            node: dev_file,
            kind: DeviceKind::Usb,
            name,
            vendor_id: Some(vid),
            product_id: Some(pid),
            manufacturer,
            product,
            driver: read_driver_name(&path),
            sysfs_path: Some(path.clone()),
            usb_bus_path: Some(path),
        });
    }

    Ok(devices)
}

fn processes_holding_linux(path: &Path) -> Result<Vec<ProcessInfo>> {
    let target = canonical_or_self(path);
    let mut processes = Vec::new();

    for entry in fs::read_dir("/proc").context("read /proc")? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(pid) = file_name.to_string_lossy().parse::<i32>().ok() else {
            continue;
        };
        let fd_dir = entry.path().join("fd");
        let Ok(fds) = fs::read_dir(fd_dir) else {
            continue;
        };

        let mut holds_target = false;
        for fd in fds.flatten() {
            let Ok(link) = fs::read_link(fd.path()) else {
                continue;
            };
            if same_device_link(&link, &target, path) {
                holds_target = true;
                break;
            }
        }

        if holds_target {
            processes.push(read_process_info(pid));
        }
    }

    processes.sort_by_key(|process| process.pid);
    Ok(processes)
}

fn is_interesting_tty(name: &str) -> bool {
    name.starts_with("ttyUSB") || name.starts_with("ttyACM")
}

fn usb_metadata(
    path: Option<&Path>,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let Some(path) = path else {
        return (None, None, None, None);
    };

    (
        read_trimmed(path.join("idVendor")),
        read_trimmed(path.join("idProduct")),
        read_trimmed(path.join("manufacturer")),
        read_trimmed(path.join("product")),
    )
}

fn find_usb_sysfs_dir(path: &Path) -> Option<PathBuf> {
    for ancestor in path.ancestors() {
        if ancestor.join("idVendor").exists() && ancestor.join("idProduct").exists() {
            return Some(ancestor.to_path_buf());
        }
    }
    None
}

fn find_usb_dev_file(path: &Path) -> Option<PathBuf> {
    let bus = read_trimmed(path.join("busnum"))?;
    let dev = read_trimmed(path.join("devnum"))?;
    Some(PathBuf::from(format!(
        "/dev/bus/usb/{:0>3}/{:0>3}",
        bus, dev
    )))
}

fn read_driver_name(path: &Path) -> Option<String> {
    let driver = path.join("driver");
    let target = fs::read_link(driver).ok()?;
    target
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
}

fn read_trimmed(path: impl AsRef<Path>) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn same_device_link(link: &Path, canonical_target: &Path, original: &Path) -> bool {
    if link == original || link == canonical_target {
        return true;
    }

    fs::canonicalize(link)
        .map(|canonical_link| canonical_link == canonical_target)
        .unwrap_or(false)
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn read_process_info(pid: i32) -> ProcessInfo {
    let command =
        read_cmdline(pid).unwrap_or_else(|| read_comm(pid).unwrap_or_else(|| format!("pid {pid}")));
    let executable = command
        .split_whitespace()
        .next()
        .unwrap_or("unknown")
        .rsplit('/')
        .next()
        .unwrap_or("unknown")
        .to_string();
    let runtime = process_runtime(pid);
    let display = friendly_command(&command);

    ProcessInfo {
        pid,
        executable,
        command,
        display,
        runtime,
    }
}

fn read_cmdline(pid: i32) -> Option<String> {
    let bytes = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if bytes.is_empty() {
        return None;
    }

    let parts = bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| {
            OsString::from_vec(part.to_vec())
                .to_string_lossy()
                .to_string()
        })
        .collect::<Vec<_>>();

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

fn read_comm(pid: i32) -> Option<String> {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn friendly_command(command: &str) -> String {
    let parts = command.split_whitespace().collect::<Vec<_>>();
    let Some(first) = parts.first() else {
        return "unknown".into();
    };
    let exe = first.rsplit('/').next().unwrap_or(first);

    if is_interpreter(exe) {
        if let Some(script) = parts.iter().skip(1).find(|arg| !arg.starts_with('-')) {
            let script_name = script.rsplit('/').next().unwrap_or(script);
            return format!("{exe} ({script_name})");
        }
    }

    exe.to_string()
}

fn is_interpreter(exe: &str) -> bool {
    matches!(
        exe,
        "python"
            | "python3"
            | "python2"
            | "node"
            | "ruby"
            | "perl"
            | "deno"
            | "bun"
            | "java"
            | "cargo"
    )
}

fn process_runtime(pid: i32) -> Option<Duration> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let end_comm = stat.rfind(") ")?;
    let after = &stat[end_comm + 2..];
    let fields = after.split_whitespace().collect::<Vec<_>>();
    let start_ticks = fields.get(19)?.parse::<u64>().ok()?;
    let uptime = fs::read_to_string("/proc/uptime").ok()?;
    let uptime_seconds = uptime.split_whitespace().next()?.parse::<f64>().ok()?;
    let start_seconds = start_ticks as f64 / CLK_TCK as f64;
    let runtime = uptime_seconds - start_seconds;

    if runtime.is_sign_negative() {
        None
    } else {
        Some(Duration::from_secs(runtime as u64))
    }
}
