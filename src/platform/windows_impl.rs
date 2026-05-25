use super::PlatformBackend;
use crate::device::{Device, DeviceKind, ProcessInfo};
use crate::translator::translate_usb;
use anyhow::{Context, Result, anyhow, bail};
use serialport::SerialPortType;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr;
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject,
};

#[derive(Debug, Default, Clone, Copy)]
pub struct WindowsPlatform;

impl PlatformBackend for WindowsPlatform {
    fn normalize_device_path(&self, input: &str) -> PathBuf {
        PathBuf::from(input)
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
        processes_holding_windows(_path)
    }

    fn terminate_processes(&self, processes: &[ProcessInfo], timeout: Duration) -> Result<()> {
        for process in processes {
            let _ = Command::new("taskkill")
                .arg("/PID")
                .arg(process.pid.to_string())
                .arg("/T")
                .status();
        }

        let wait_ms = timeout.as_millis().min(u32::MAX as u128) as u32;
        for process in processes {
            if !is_process_alive(process.pid) {
                continue;
            }

            let handle = open_process(process.pid)?;
            let wait = unsafe { WaitForSingleObject(handle, wait_ms) };
            if wait == WAIT_TIMEOUT && is_process_alive(process.pid) {
                let ok = unsafe { TerminateProcess(handle, 1) };
                if ok == 0 {
                    let _ = unsafe { CloseHandle(handle) };
                    return Err(std::io::Error::last_os_error())
                        .with_context(|| format!("TerminateProcess pid={}", process.pid));
                }
            } else if wait != WAIT_OBJECT_0 && wait != WAIT_TIMEOUT {
                let _ = unsafe { CloseHandle(handle) };
                return Err(anyhow!(
                    "WaitForSingleObject failed for pid={}",
                    process.pid
                ));
            }
            let _ = unsafe { CloseHandle(handle) };
        }

        Ok(())
    }

    fn reset_usb(&self, _device: &Device) -> Result<()> {
        bail!("Windows USB reset backend is not implemented yet")
    }
}

fn processes_holding_windows(path: &Path) -> Result<Vec<ProcessInfo>> {
    let resource = restart_manager_resource(path);
    let wide_resource = to_wide_null(&resource);
    let resources = [wide_resource.as_ptr()];
    let session = RestartManagerSession::start()?;

    let register_error = unsafe {
        RmRegisterResources(
            session.handle,
            resources.len() as u32,
            resources.as_ptr(),
            0,
            ptr::null(),
            0,
            ptr::null(),
        )
    };
    if register_error != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    let mut needed = 0;
    let mut count = 0;
    let mut reboot_reasons = 0;
    let first_error = unsafe {
        RmGetList(
            session.handle,
            &mut needed,
            &mut count,
            ptr::null_mut(),
            &mut reboot_reasons,
        )
    };

    if first_error == ERROR_SUCCESS && needed == 0 {
        return Ok(Vec::new());
    }
    if first_error != ERROR_MORE_DATA && first_error != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
    count = needed;
    let second_error = unsafe {
        RmGetList(
            session.handle,
            &mut needed,
            &mut count,
            infos.as_mut_ptr(),
            &mut reboot_reasons,
        )
    };
    if second_error != ERROR_SUCCESS {
        return Ok(Vec::new());
    }

    let mut processes = infos
        .into_iter()
        .take(count as usize)
        .filter_map(process_from_restart_manager)
        .collect::<Vec<_>>();
    processes.sort_by_key(|process| process.pid);
    processes.dedup_by_key(|process| process.pid);
    Ok(processes)
}

struct RestartManagerSession {
    handle: u32,
}

impl RestartManagerSession {
    fn start() -> Result<Self> {
        let mut handle = 0;
        let mut key = vec![0u16; (CCH_RM_SESSION_KEY + 1) as usize];
        let error = unsafe { RmStartSession(&mut handle, 0, key.as_mut_ptr()) };
        if error != ERROR_SUCCESS {
            return Err(std::io::Error::from_raw_os_error(error as i32)).context("RmStartSession");
        }
        Ok(Self { handle })
    }
}

impl Drop for RestartManagerSession {
    fn drop(&mut self) {
        unsafe {
            RmEndSession(self.handle);
        }
    }
}

fn process_from_restart_manager(info: RM_PROCESS_INFO) -> Option<ProcessInfo> {
    let pid = i32::try_from(info.Process.dwProcessId).ok()?;
    let app_name = from_wide_lossy(&info.strAppName).unwrap_or_else(|| format!("pid {pid}"));
    Some(ProcessInfo {
        pid,
        executable: app_name.clone(),
        command: app_name.clone(),
        display: app_name,
        runtime: process_runtime_from_filetime(
            info.Process.ProcessStartTime.dwHighDateTime,
            info.Process.ProcessStartTime.dwLowDateTime,
        ),
    })
}

fn restart_manager_resource(path: &Path) -> String {
    let text = path.to_string_lossy();
    if looks_like_com_port(&text) {
        format!(r"\\.\{}", text.trim_start_matches(r"\\."))
    } else {
        text.to_string()
    }
}

fn looks_like_com_port(value: &str) -> bool {
    let value = value.trim_start_matches(r"\\.\").to_ascii_uppercase();
    value.len() > 3 && value.starts_with("COM") && value[3..].chars().all(|ch| ch.is_ascii_digit())
}

fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_lossy(value: &[u16]) -> Option<String> {
    let len = value.iter().position(|ch| *ch == 0).unwrap_or(value.len());
    let text = String::from_utf16_lossy(&value[..len]).trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn is_process_alive(pid: i32) -> bool {
    open_process(pid)
        .map(|handle| {
            let wait = unsafe { WaitForSingleObject(handle, 0) };
            let _ = unsafe { CloseHandle(handle) };
            wait == WAIT_TIMEOUT
        })
        .unwrap_or(false)
}

fn open_process(pid: i32) -> Result<HANDLE> {
    let pid = u32::try_from(pid).context("pid out of range")?;
    let handle = unsafe { OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid) };
    if handle.is_null() {
        Err(std::io::Error::last_os_error()).with_context(|| format!("OpenProcess pid={pid}"))
    } else {
        Ok(handle)
    }
}

fn process_runtime_from_filetime(high: u32, low: u32) -> Option<Duration> {
    const WINDOWS_TICKS_PER_SECOND: u64 = 10_000_000;
    const UNIX_EPOCH_AS_WINDOWS_TICKS: u64 = 116_444_736_000_000_000;

    let start_ticks = ((high as u64) << 32) | low as u64;
    if start_ticks < UNIX_EPOCH_AS_WINDOWS_TICKS {
        return None;
    }

    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let now_ticks = UNIX_EPOCH_AS_WINDOWS_TICKS
        + now.as_secs() * WINDOWS_TICKS_PER_SECOND
        + u64::from(now.subsec_nanos() / 100);

    if now_ticks <= start_ticks {
        None
    } else {
        Some(Duration::from_secs(
            (now_ticks - start_ticks) / WINDOWS_TICKS_PER_SECOND,
        ))
    }
}
