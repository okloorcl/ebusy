use crate::device::{Device, ProcessInfo};
use crate::platform::{self, PlatformBackend};
use anyhow::{Context, Result};
use std::time::Duration;

pub fn free_device(device: &Device, timeout: Duration, dry_run: bool) -> Result<Vec<ProcessInfo>> {
    let backend = platform::backend();
    let processes = backend.processes_holding(&device.node)?;
    if processes.is_empty() || dry_run {
        return Ok(processes);
    }

    backend
        .terminate_processes(&processes, timeout)
        .with_context(|| format!("free {}", device.node.display()))?;

    Ok(processes)
}
