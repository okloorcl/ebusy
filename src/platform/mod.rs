use crate::device::{Device, ProcessInfo};
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(target_os = "linux")]
mod linux_impl;
#[cfg(target_os = "macos")]
mod macos_impl;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod unsupported_impl;
#[cfg(target_os = "windows")]
mod windows_impl;

#[cfg(target_os = "linux")]
pub type ActivePlatform = linux_impl::LinuxPlatform;
#[cfg(target_os = "macos")]
pub type ActivePlatform = macos_impl::MacosPlatform;
#[cfg(target_os = "windows")]
pub type ActivePlatform = windows_impl::WindowsPlatform;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub type ActivePlatform = unsupported_impl::UnsupportedPlatform;

pub trait PlatformBackend: Default {
    fn normalize_device_path(&self, input: &str) -> PathBuf;
    fn list_devices(&self, include_all: bool) -> Result<Vec<Device>>;
    fn processes_holding(&self, path: &Path) -> Result<Vec<ProcessInfo>>;
    fn terminate_processes(&self, processes: &[ProcessInfo], timeout: Duration) -> Result<()>;
    fn reset_usb(&self, device: &Device) -> Result<()>;

    fn find_device(&self, input: &str) -> Result<Option<Device>> {
        let wanted = self.normalize_device_path(input);
        Ok(self
            .list_devices(true)?
            .into_iter()
            .find(|device| device.node == wanted || device.node.file_name() == wanted.file_name()))
    }
}

pub fn backend() -> ActivePlatform {
    ActivePlatform::default()
}
