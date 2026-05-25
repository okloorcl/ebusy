use super::PlatformBackend;
use crate::device::{Device, ProcessInfo};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Default, Clone, Copy)]
pub struct UnsupportedPlatform;

impl PlatformBackend for UnsupportedPlatform {
    fn normalize_device_path(&self, input: &str) -> PathBuf {
        PathBuf::from(input)
    }

    fn list_devices(&self, _include_all: bool) -> Result<Vec<Device>> {
        bail!("this platform is not supported yet")
    }

    fn processes_holding(&self, _path: &Path) -> Result<Vec<ProcessInfo>> {
        Ok(Vec::new())
    }

    fn terminate_processes(&self, _processes: &[ProcessInfo], _timeout: Duration) -> Result<()> {
        bail!("this platform does not support freeing devices yet")
    }

    fn reset_usb(&self, _device: &Device) -> Result<()> {
        bail!("this platform does not support USB reset yet")
    }
}
