use crate::device::ProcessInfo;
use crate::platform::{self, PlatformBackend};
use anyhow::Result;
use std::path::Path;

pub fn process_label(processes: &[ProcessInfo]) -> String {
    match processes {
        [] => "-".to_string(),
        [one] => one.display.clone(),
        many => format!("{} (+{})", many[0].display, many.len() - 1),
    }
}

pub fn busy_status(processes: &[ProcessInfo]) -> &'static str {
    if processes.is_empty() { "FREE" } else { "BUSY" }
}

pub fn inspect_path(path: &Path) -> Result<Vec<ProcessInfo>> {
    platform::backend().processes_holding(path)
}
