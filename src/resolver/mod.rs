use crate::device::Device;
use crate::platform::{self, PlatformBackend};
use anyhow::Result;
use std::path::PathBuf;

pub fn normalize_device_path(input: &str) -> PathBuf {
    platform::backend().normalize_device_path(input)
}

pub fn list_devices(include_all: bool) -> Result<Vec<Device>> {
    platform::backend().list_devices(include_all)
}

pub fn find_device(input: &str) -> Result<Option<Device>> {
    platform::backend().find_device(input)
}

pub fn reset_usb(device: &Device) -> Result<()> {
    platform::backend().reset_usb(device)
}
