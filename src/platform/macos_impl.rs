use super::PlatformBackend;
use crate::device::{Device, DeviceKind, ProcessInfo};
use crate::translator::translate_usb;
use anyhow::{Result, bail};
use serialport::SerialPortType;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[derive(Debug, Default, Clone, Copy)]
pub struct MacosPlatform;

impl PlatformBackend for MacosPlatform {
    fn normalize_device_path(&self, input: &str) -> PathBuf {
        let path = Path::new(input);
        if path.is_absolute() || input.contains('/') {
            path.to_path_buf()
        } else {
            PathBuf::from("/dev").join(input)
        }
    }

    fn list_devices(&self, _include_all: bool) -> Result<Vec<Device>> {
        let mut devices = Vec::new();

        for port in serialport::available_ports()? {
            let mut device = Device {
                node: PathBuf::from(&port.port_name),
                kind: DeviceKind::Serial,
                name: port.port_name.clone(),
                vendor_id: None,
                product_id: None,
                manufacturer: None,
                product: None,
                driver: None,
                sysfs_path: None,
                usb_bus_path: None,
            };

            if let SerialPortType::UsbPort(info) = port.port_type {
                let vid = format!("{:04x}", info.vid);
                let pid = format!("{:04x}", info.pid);
                device.vendor_id = Some(vid.clone());
                device.product_id = Some(pid.clone());
                device.manufacturer = info.manufacturer;
                device.product = info.product;
                device.name = translate_usb(
                    Some(&vid),
                    Some(&pid),
                    device.manufacturer.as_deref(),
                    device.product.as_deref(),
                );
            }

            devices.push(device);
        }

        devices.sort_by(|a, b| a.node.cmp(&b.node));
        Ok(devices)
    }

    fn processes_holding(&self, _path: &Path) -> Result<Vec<ProcessInfo>> {
        processes_holding_macos(_path)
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

    fn reset_usb(&self, _device: &Device) -> Result<()> {
        bail!("macOS USB reset backend is not implemented yet")
    }
}

fn processes_holding_macos(path: &Path) -> Result<Vec<ProcessInfo>> {
    let output = Command::new("lsof")
        .arg("-nP")
        .arg("-F")
        .arg("pc")
        .arg("--")
        .arg(path)
        .output();

    let Ok(output) = output else {
        return Ok(Vec::new());
    };
    if !output.status.success() {
        return Ok(Vec::new());
    }

    let mut processes = Vec::new();
    let mut current_pid = None;
    let mut current_command = None;

    for line in String::from_utf8_lossy(&output.stdout).lines() {
        if let Some(pid) = line
            .strip_prefix('p')
            .and_then(|value| value.parse::<i32>().ok())
        {
            if let Some(process) = build_process(current_pid.take(), current_command.take()) {
                processes.push(process);
            }
            current_pid = Some(pid);
        } else if let Some(command) = line.strip_prefix('c') {
            current_command = Some(command.to_string());
        }
    }

    if let Some(process) = build_process(current_pid, current_command) {
        processes.push(process);
    }

    processes.sort_by_key(|process| process.pid);
    processes.dedup_by_key(|process| process.pid);
    Ok(processes)
}

fn build_process(pid: Option<i32>, command: Option<String>) -> Option<ProcessInfo> {
    let pid = pid?;
    let command = command.unwrap_or_else(|| format!("pid {pid}"));
    let full_command = read_command(pid).unwrap_or_else(|| command.clone());
    let executable = command
        .split_whitespace()
        .next()
        .unwrap_or("unknown")
        .rsplit('/')
        .next()
        .unwrap_or("unknown")
        .to_string();
    let display = friendly_command(&full_command);

    Some(ProcessInfo {
        pid,
        executable,
        command: full_command,
        display,
        runtime: process_runtime(pid),
    })
}

fn read_command(pid: i32) -> Option<String> {
    let output = Command::new("ps")
        .arg("-p")
        .arg(pid.to_string())
        .arg("-o")
        .arg("command=")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let command = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if command.is_empty() {
        None
    } else {
        Some(command)
    }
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

fn is_process_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn process_runtime(pid: i32) -> Option<Duration> {
    let output = Command::new("ps")
        .arg("-p")
        .arg(pid.to_string())
        .arg("-o")
        .arg("etimes=")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let seconds = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<u64>()
        .ok()?;
    Some(Duration::from_secs(seconds))
}
